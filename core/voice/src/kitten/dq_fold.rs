//! Constant-folds weight-only `DequantizeLinear` nodes in Kitten's ONNX graph.
//!
//! Kitten 2 nano stores 159 INT8 weight tensors that ONNX Runtime dequantizes to FP32 on every inference call (and
//! duplicates across ALBERT's shared layers under Level3 optimization). Folding them once into FP32 initializers
//! computes the exact same `(q - zero_point) * scale` values up front, eliminating runtime dequantization and letting
//! ONNX Runtime optimize the FP32 graph cleanly.
//!
//! A `DequantizeLinear` that feeds only one `MatMul` is left alone. ONNX Runtime fuses that pair into
//! `com.microsoft:MatMulNBits`, which multiplies in INT8, so the same fusion has to happen here. Folding it would turn
//! the product into an FP32 `MatMul` and change the audio.

use std::collections::{HashMap, HashSet};

use anyhow::{Result, ensure};

const TENSOR_FLOAT: u64 = 1;
const TENSOR_INT8: u64 = 3;

struct Tensor<'a> {
    name: String,
    dtype: u64,
    dims: Vec<usize>,
    raw: &'a [u8],
}

struct DqNode {
    output: String,
    x: String,
    scale: String,
    zero_point: Option<String>,
    axis: i64,
}

/// Returns the model bytes with all constant INT8 `DequantizeLinear` nodes replaced by FP32 initializers.
/// Returns `Ok(None)` if the graph has no foldable nodes.
pub(super) fn fold_dequantize_linear(model: &[u8]) -> Result<Option<Vec<u8>>> {
    let Some(graph_span) = iter_fields(model, 0, model.len())?
        .into_iter()
        .find_map(|f| (f.number == 7 && f.wire == 2).then_some(f.payload))
    else {
        return Ok(None);
    };

    let graph_fields = iter_fields(model, graph_span.0, graph_span.1)?;
    let mut inits: HashMap<String, Tensor<'_>> = HashMap::new();
    for field in &graph_fields {
        if field.number == 5
            && field.wire == 2
            && let Some(tensor) = parse_tensor(model, field.payload.0, field.payload.1)?
        {
            inits.insert(tensor.name.clone(), tensor);
        }
    }

    let mut nodes: Vec<ParsedNode> = Vec::new();
    for field in &graph_fields {
        if field.number == 1 && field.wire == 2 {
            nodes.push(parse_node(model, field.payload.0, field.payload.1)?);
        }
    }
    let mut consumers: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
    for node in &nodes {
        for (index, input) in node.inputs.iter().enumerate() {
            consumers
                .entry(input.as_str())
                .or_default()
                .push((node.op.as_str(), index));
        }
    }

    let mut dqs: Vec<DqNode> = Vec::new();
    let mut non_dq_inputs: HashSet<String> = HashSet::new();
    for parsed in &nodes {
        if parsed.op == "DequantizeLinear"
            && parsed.outputs.len() == 1
            && !feeds_one_matmul(&consumers, &parsed.outputs[0])
            && (parsed.inputs.len() == 2 || parsed.inputs.len() == 3)
            && let Some(x) = inits.get(&parsed.inputs[0])
            && x.dtype == TENSOR_INT8
            && !x.raw.is_empty()
            && let Some(s) = inits.get(&parsed.inputs[1])
            && s.dtype == TENSOR_FLOAT
            && !s.raw.is_empty()
            && parsed.inputs.get(2).is_none_or(|z| {
                inits
                    .get(z)
                    .is_some_and(|t| t.dtype == TENSOR_INT8 && !t.raw.is_empty())
            })
        {
            dqs.push(DqNode {
                output: parsed.outputs[0].clone(),
                x: parsed.inputs[0].clone(),
                scale: parsed.inputs[1].clone(),
                zero_point: parsed.inputs.get(2).cloned(),
                axis: parsed.axis.unwrap_or(1),
            });
        } else {
            non_dq_inputs.extend(parsed.inputs.iter().cloned());
        }
    }

    if dqs.is_empty() {
        return Ok(None);
    }

    let dq_outputs: HashSet<&str> = dqs.iter().map(|n| n.output.as_str()).collect();
    let mut drop_inits: HashSet<&str> = HashSet::new();
    for dq in &dqs {
        for name in [
            Some(dq.x.as_str()),
            Some(dq.scale.as_str()),
            dq.zero_point.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            if !non_dq_inputs.contains(name) {
                drop_inits.insert(name);
            }
        }
    }

    let mut folded_inits: Vec<Vec<u8>> = Vec::with_capacity(dqs.len());
    let mut added_bytes = 0usize;
    for dq in &dqs {
        let x = &inits[&dq.x];
        let scale = &inits[&dq.scale];
        let zp = dq.zero_point.as_ref().map(|z| &inits[z]);
        let raw_f32 = dequantize_i8(x, scale, zp, dq.axis)?;
        let encoded = encode_f32_tensor(&dq.output, &x.dims, &raw_f32);
        added_bytes += encoded.len() + 8;
        folded_inits.push(encoded);
    }

    let mut new_graph = Vec::with_capacity((graph_span.1 - graph_span.0) + added_bytes);
    for field in &graph_fields {
        if field.number == 1 && field.wire == 2 {
            let parsed = parse_node(model, field.payload.0, field.payload.1)?;
            if parsed.op == "DequantizeLinear"
                && parsed.outputs.len() == 1
                && dq_outputs.contains(parsed.outputs[0].as_str())
            {
                continue;
            }
        } else if field.number == 5
            && field.wire == 2
            && let Some(tensor) = parse_tensor(model, field.payload.0, field.payload.1)?
            && drop_inits.contains(tensor.name.as_str())
        {
            continue;
        }
        new_graph.extend_from_slice(&model[field.raw.0..field.raw.1]);
    }
    for init in &folded_inits {
        write_bytes_field(&mut new_graph, 5, init);
    }

    let mut new_model = Vec::with_capacity(model.len() + added_bytes);
    for field in iter_fields(model, 0, model.len())? {
        if field.number == 7 && field.wire == 2 {
            write_bytes_field(&mut new_model, 7, &new_graph);
        } else {
            new_model.extend_from_slice(&model[field.raw.0..field.raw.1]);
        }
    }

    Ok(Some(new_model))
}

/// ONNX Runtime's `DQMatMulToMatMulNBits` fusion needs the dequantized weight to be the second input of its only
/// consumer, a `MatMul`.
fn feeds_one_matmul(consumers: &HashMap<&str, Vec<(&str, usize)>>, output: &str) -> bool {
    matches!(
        consumers.get(output).map(Vec::as_slice),
        Some([("MatMul", 1)])
    )
}

fn dequantize_i8(
    x: &Tensor<'_>,
    scale: &Tensor<'_>,
    zp: Option<&Tensor<'_>>,
    axis: i64,
) -> Result<Vec<u8>> {
    let n = x.raw.len();
    let scales: Vec<f32> = scale
        .raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|b| f32::from_le_bytes(*b))
        .collect();
    let zps: Vec<i8> = match zp {
        Some(z) => z.raw.iter().map(|&b| b as i8).collect(),
        None => vec![0i8; scales.len()],
    };
    ensure!(
        !scales.is_empty() && scales.len() == zps.len(),
        "Invalid DequantizeLinear scale/zero_point lengths."
    );

    let mut out = vec![0u8; n * 4];
    if scales.len() == 1 {
        let sc = scales[0];
        let z = f32::from(zps[0]);
        for (i, &q) in x.raw.iter().enumerate() {
            let val = (f32::from(q as i8) - z) * sc;
            out[i * 4..(i + 1) * 4].copy_from_slice(&val.to_le_bytes());
        }
        return Ok(out);
    }

    let rank = x.dims.len() as i64;
    let ax = if axis < 0 { rank + axis } else { axis };
    ensure!(
        ax >= 0 && (ax as usize) < x.dims.len(),
        "DequantizeLinear axis {axis} out of bounds for rank {rank}."
    );
    let ax = ax as usize;
    let axis_len = x.dims[ax];
    ensure!(
        scales.len() == axis_len,
        "DequantizeLinear scale length {} does not match axis length {axis_len}.",
        scales.len()
    );
    let outer: usize = x.dims[..ax].iter().product();
    let inner: usize = x.dims[ax + 1..].iter().product();
    ensure!(
        outer
            .checked_mul(axis_len)
            .and_then(|v| v.checked_mul(inner))
            == Some(n),
        "DequantizeLinear tensor dimensions do not match raw byte length."
    );

    let mut idx = 0usize;
    for _ in 0..outer {
        for a in 0..axis_len {
            let sc = scales[a];
            let z = f32::from(zps[a]);
            for &q in &x.raw[idx..idx + inner] {
                let val = (f32::from(q as i8) - z) * sc;
                out[idx * 4..(idx + 1) * 4].copy_from_slice(&val.to_le_bytes());
                idx += 1;
            }
        }
    }
    Ok(out)
}

fn encode_f32_tensor(name: &str, dims: &[usize], raw_f32: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len() + raw_f32.len() + 32);
    for &d in dims {
        write_varint_field(&mut out, 1, d as u64);
    }
    write_varint_field(&mut out, 2, TENSOR_FLOAT);
    write_bytes_field(&mut out, 8, name.as_bytes());
    write_bytes_field(&mut out, 9, raw_f32);
    out
}

struct Field {
    number: u64,
    wire: u64,
    varint: u64,
    payload: (usize, usize),
    raw: (usize, usize),
}

struct ParsedNode {
    op: String,
    inputs: Vec<String>,
    outputs: Vec<String>,
    axis: Option<i64>,
}

fn parse_node(buf: &[u8], start: usize, end: usize) -> Result<ParsedNode> {
    let mut op = String::new();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    let mut axis = None;
    for f in iter_fields(buf, start, end)? {
        match (f.number, f.wire) {
            (1, 2) => inputs.push(std::str::from_utf8(&buf[f.payload.0..f.payload.1])?.to_owned()),
            (2, 2) => outputs.push(std::str::from_utf8(&buf[f.payload.0..f.payload.1])?.to_owned()),
            (4, 2) => op = std::str::from_utf8(&buf[f.payload.0..f.payload.1])?.to_owned(),
            (5, 2) => {
                let mut attr_name = "";
                let mut attr_i = None;
                for af in iter_fields(buf, f.payload.0, f.payload.1)? {
                    match (af.number, af.wire) {
                        (1, 2) => {
                            attr_name = std::str::from_utf8(&buf[af.payload.0..af.payload.1])?
                        }
                        (3, 0) => attr_i = Some(af.varint as i64),
                        _ => {}
                    }
                }
                if attr_name == "axis" {
                    axis = attr_i;
                }
            }
            _ => {}
        }
    }
    Ok(ParsedNode {
        op,
        inputs,
        outputs,
        axis,
    })
}

fn parse_tensor(buf: &[u8], start: usize, end: usize) -> Result<Option<Tensor<'_>>> {
    let mut name = String::new();
    let mut dtype = 0u64;
    let mut dims = Vec::new();
    let mut raw: &[u8] = &[];
    for f in iter_fields(buf, start, end)? {
        match (f.number, f.wire) {
            (1, 0) => dims.push(f.varint as usize),
            (1, 2) => {
                let mut p = f.payload.0;
                while p < f.payload.1 {
                    let (d, next) = read_varint(buf, p)?;
                    dims.push(d as usize);
                    p = next;
                }
            }
            (2, 0) => dtype = f.varint,
            (8, 2) => name = std::str::from_utf8(&buf[f.payload.0..f.payload.1])?.to_owned(),
            (9, 2) => raw = &buf[f.payload.0..f.payload.1],
            _ => {}
        }
    }
    if name.is_empty() {
        return Ok(None);
    }
    Ok(Some(Tensor {
        name,
        dtype,
        dims,
        raw,
    }))
}

fn iter_fields(buf: &[u8], start: usize, end: usize) -> Result<Vec<Field>> {
    let mut out = Vec::new();
    let mut pos = start;
    while pos < end {
        let raw_start = pos;
        let (tag, next) = read_varint(buf, pos)?;
        pos = next;
        let number = tag >> 3;
        let wire = tag & 7;
        let (varint, payload) = match wire {
            0 => {
                let (v, next) = read_varint(buf, pos)?;
                pos = next;
                (v, (0, 0))
            }
            1 => {
                ensure!(pos + 8 <= end, "Truncated fixed64 field in ONNX protobuf.");
                let span = (pos, pos + 8);
                pos += 8;
                (0, span)
            }
            2 => {
                let (len, next) = read_varint(buf, pos)?;
                let len = len as usize;
                pos = next;
                ensure!(
                    pos.checked_add(len).is_some_and(|e| e <= end),
                    "Truncated bytes field in ONNX protobuf."
                );
                let span = (pos, pos + len);
                pos += len;
                (0, span)
            }
            5 => {
                ensure!(pos + 4 <= end, "Truncated fixed32 field in ONNX protobuf.");
                let span = (pos, pos + 4);
                pos += 4;
                (0, span)
            }
            _ => anyhow::bail!("Unsupported protobuf wire type {wire}."),
        };
        out.push(Field {
            number,
            wire,
            varint,
            payload,
            raw: (raw_start, pos),
        });
    }
    Ok(out)
}

fn read_varint(buf: &[u8], mut pos: usize) -> Result<(u64, usize)> {
    let mut result = 0u64;
    let mut shift = 0u32;
    loop {
        ensure!(pos < buf.len(), "Truncated varint in ONNX protobuf.");
        let byte = buf[pos];
        pos += 1;
        result |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Ok((result, pos));
        }
        shift += 7;
        ensure!(shift < 64, "Varint overflow in ONNX protobuf.");
    }
}

fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    loop {
        let byte = (value & 0x7f) as u8;
        value >>= 7;
        if value == 0 {
            out.push(byte);
            return;
        }
        out.push(byte | 0x80);
    }
}

fn write_varint_field(out: &mut Vec<u8>, number: u64, value: u64) {
    write_varint(out, number << 3);
    write_varint(out, value);
}

fn write_bytes_field(out: &mut Vec<u8>, number: u64, payload: &[u8]) {
    write_varint(out, (number << 3) | 2);
    write_varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_i8_tensor(name: &str, dims: &[usize], data: &[i8]) -> Vec<u8> {
        let mut out = Vec::new();
        for &d in dims {
            write_varint_field(&mut out, 1, d as u64);
        }
        write_varint_field(&mut out, 2, TENSOR_INT8);
        write_bytes_field(&mut out, 8, name.as_bytes());
        let raw: Vec<u8> = data.iter().map(|&v| v as u8).collect();
        write_bytes_field(&mut out, 9, &raw);
        out
    }

    fn encode_dq_node(inputs: &[&str], output: &str, axis: i64) -> Vec<u8> {
        let mut out = Vec::new();
        for i in inputs {
            write_bytes_field(&mut out, 1, i.as_bytes());
        }
        write_bytes_field(&mut out, 2, output.as_bytes());
        write_bytes_field(&mut out, 4, b"DequantizeLinear");
        let mut attr = Vec::new();
        write_bytes_field(&mut attr, 1, b"axis");
        write_varint_field(&mut attr, 3, axis as u64);
        write_bytes_field(&mut out, 5, &attr);
        out
    }

    #[test]
    fn folds_per_axis_int8_dequantize_linear_into_exact_f32_initializer() {
        let mut graph = Vec::new();
        write_bytes_field(
            &mut graph,
            1,
            &encode_dq_node(&["w_q", "w_s", "w_z"], "w_dq", 1),
        );
        write_bytes_field(
            &mut graph,
            5,
            &encode_i8_tensor("w_q", &[2, 2], &[10, -5, 20, 4]),
        );
        let scales: Vec<u8> = [0.5f32, 2.0f32]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
        write_bytes_field(&mut graph, 5, &encode_f32_tensor("w_s", &[2], &scales));
        write_bytes_field(&mut graph, 5, &encode_i8_tensor("w_z", &[2], &[2, -1]));

        let mut model = Vec::new();
        write_varint_field(&mut model, 1, 9);
        write_bytes_field(&mut model, 7, &graph);

        let folded = fold_dequantize_linear(&model).unwrap().unwrap();
        let g = iter_fields(&folded, 0, folded.len())
            .unwrap()
            .into_iter()
            .find(|f| f.number == 7 && f.wire == 2)
            .unwrap();
        let fields = iter_fields(&folded, g.payload.0, g.payload.1).unwrap();
        assert!(!fields.iter().any(|f| f.number == 1));
        let inits: Vec<_> = fields
            .iter()
            .filter(|f| f.number == 5 && f.wire == 2)
            .map(|f| {
                parse_tensor(&folded, f.payload.0, f.payload.1)
                    .unwrap()
                    .unwrap()
            })
            .collect();
        assert_eq!(inits.len(), 1);
        assert_eq!(inits[0].name, "w_dq");
        assert_eq!(inits[0].dtype, TENSOR_FLOAT);
        assert_eq!(inits[0].dims, [2, 2]);
        let vals: Vec<f32> = inits[0]
            .raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes(*b))
            .collect();
        assert_eq!(vals, [4.0, -8.0, 9.0, 10.0]);
    }

    fn encode_matmul_node(name: &str, inputs: &[&str], output: &str) -> Vec<u8> {
        let mut out = Vec::new();
        for i in inputs {
            write_bytes_field(&mut out, 1, i.as_bytes());
        }
        write_bytes_field(&mut out, 2, output.as_bytes());
        write_bytes_field(&mut out, 3, name.as_bytes());
        write_bytes_field(&mut out, 4, b"MatMul");
        out
    }

    fn f32_tensor(name: &str, dims: &[usize], values: &[f32]) -> Vec<u8> {
        let raw: Vec<u8> = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        encode_f32_tensor(name, dims, &raw)
    }

    /// A graph with two weights: `single` feeds one MatMul, `shared` feeds two.
    fn two_weight_model() -> Vec<u8> {
        let mut graph = Vec::new();
        for (output, q, s, z) in [
            ("single_dq", "single_q", "single_s", "single_z"),
            ("shared_dq", "shared_q", "shared_s", "shared_z"),
        ] {
            write_bytes_field(&mut graph, 1, &encode_dq_node(&[q, s, z], output, 1));
            write_bytes_field(&mut graph, 5, &encode_i8_tensor(q, &[2, 2], &[1, 2, 3, 4]));
            write_bytes_field(&mut graph, 5, &f32_tensor(s, &[2], &[1.0, 1.0]));
            write_bytes_field(&mut graph, 5, &encode_i8_tensor(z, &[2], &[0, 0]));
        }
        for (name, weight) in [("a", "single_dq"), ("b", "shared_dq"), ("c", "shared_dq")] {
            write_bytes_field(
                &mut graph,
                1,
                &encode_matmul_node(name, &["x", weight], &format!("{name}_out")),
            );
        }
        let mut model = Vec::new();
        write_varint_field(&mut model, 1, 9);
        write_bytes_field(&mut model, 7, &graph);
        model
    }

    #[test]
    fn leaves_a_weight_that_feeds_one_matmul_for_onnx_runtime_to_fuse() {
        let folded = fold_dequantize_linear(&two_weight_model())
            .unwrap()
            .unwrap();
        let graph = iter_fields(&folded, 0, folded.len())
            .unwrap()
            .into_iter()
            .find(|f| f.number == 7 && f.wire == 2)
            .unwrap();
        let fields = iter_fields(&folded, graph.payload.0, graph.payload.1).unwrap();
        let dq_outputs: Vec<String> = fields
            .iter()
            .filter(|f| f.number == 1)
            .map(|f| parse_node(&folded, f.payload.0, f.payload.1).unwrap())
            .filter(|node| node.op == "DequantizeLinear")
            .flat_map(|node| node.outputs)
            .collect();
        assert_eq!(dq_outputs, ["single_dq"]);
        let inits: Vec<String> = fields
            .iter()
            .filter(|f| f.number == 5)
            .map(|f| {
                parse_tensor(&folded, f.payload.0, f.payload.1)
                    .unwrap()
                    .unwrap()
                    .name
            })
            .collect();
        for kept in ["single_q", "single_s", "single_z", "shared_dq"] {
            assert!(inits.iter().any(|name| name == kept), "{kept} is missing");
        }
        for gone in ["shared_q", "shared_s", "shared_z"] {
            assert!(
                !inits.iter().any(|name| name == gone),
                "{gone} is still there"
            );
        }
    }
}
