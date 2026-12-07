use anyhow::{Context, Result, ensure};
use ort::session::{Session, SessionInputValue};
use ort::value::{DynValue, Tensor, TensorElementType, ValueType};

pub(super) struct StatefulSession {
    session: Session,
    initial: Vec<DynValue>,
    input_count: usize,
    output_count: usize,
}

impl StatefulSession {
    pub fn new(session: Session, input_count: usize, output_count: usize) -> Result<Self> {
        let inputs = session
            .inputs()
            .get(input_count..)
            .context("Missing Pocket model inputs.")?;
        let outputs = session
            .outputs()
            .get(output_count..)
            .context("Missing Pocket model outputs.")?;
        ensure!(
            inputs.len() == outputs.len(),
            "Mismatched Pocket model state."
        );

        let mut initial = Vec::with_capacity(inputs.len());
        for (index, (input, output)) in inputs.iter().zip(outputs).enumerate() {
            ensure!(
                input.name() == format!("state_{index}")
                    && output.name() == format!("out_state_{index}"),
                "Unexpected Pocket model state order."
            );
            let ValueType::Tensor { ty, shape, .. } = input.dtype() else {
                anyhow::bail!("Unexpected Pocket model state type.");
            };
            let shape: Vec<_> = shape.iter().map(|&d| d.max(0) as usize).collect();
            let len = shape.iter().product();
            initial.push(match ty {
                TensorElementType::Float32 => {
                    Tensor::from_array((shape, vec![0.0_f32; len]))?.into_dyn()
                }
                TensorElementType::Int64 => {
                    Tensor::from_array((shape, vec![0_i64; len]))?.into_dyn()
                }
                TensorElementType::Bool => {
                    Tensor::from_array((shape, vec![false; len]))?.into_dyn()
                }
                _ => anyhow::bail!("Unsupported Pocket model state type."),
            });
        }
        Ok(Self {
            session,
            initial,
            input_count,
            output_count,
        })
    }

    pub fn run<const N: usize>(
        &mut self,
        input: [SessionInputValue<'_>; N],
        state: Option<&[DynValue]>,
    ) -> Result<(Vec<DynValue>, Vec<DynValue>)> {
        debug_assert_eq!(N, self.input_count);
        let state = state.unwrap_or(&self.initial);
        let args: Vec<_> = input
            .into_iter()
            .chain(state.iter().map(SessionInputValue::from))
            .collect();
        let mut values = self
            .session
            .run(args.as_slice())?
            .into_iter()
            .map(|(_, value)| value);
        let outputs = values.by_ref().take(self.output_count).collect();
        Ok((outputs, values.collect()))
    }
}
