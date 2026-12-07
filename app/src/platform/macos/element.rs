//! An `AXUIElement` as the page reader's [`Element`]. Mirrors the `AXUIElement` extension in `AXSource.swift`.

use std::hash::{Hash as _, Hasher as _};
use std::ptr::{self, NonNull};

use berang_text::page::start::{Rect, TextRange};
use objc2_application_services::{
    AXCopyMultipleAttributeOptions, AXError, AXUIElement, AXValue, AXValueType,
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFRange, CFRetained, CFString, CFType, CFURL, CGRect, Type, kCFBooleanTrue,
};

use crate::platform::ax::source::{Attributes, Description, Element};

/// How long a request to an app may take before it counts as failed.
const MESSAGING_TIMEOUT: f32 = 1.0;

#[derive(Clone)]
pub struct AxElement(CFRetained<AXUIElement>);

// SAFETY: An `AXUIElement` is an immutable reference to an element in another process. CoreFoundation retains and
// releases it atomically, and the Accessibility API may be called from any thread.
unsafe impl Send for AxElement {}
// SAFETY: See above. Calls through a shared reference only send requests to the app.
unsafe impl Sync for AxElement {}

impl AxElement {
    /// The top-level element of the app with process `pid`. Electron apps build their accessibility tree only when
    /// asked, and Chrome builds a page's tree once a client asks for the application's role, as screen readers do.
    pub fn application(pid: i32) -> Self {
        // SAFETY: Creating an element has no preconditions.
        let app = Self(unsafe { AXUIElement::new_application(pid) });
        // SAFETY: `app` is a live element.
        unsafe { app.0.set_messaging_timeout(MESSAGING_TIMEOUT) };
        if let Some(yes) = unsafe { kCFBooleanTrue } {
            app.set("AXManualAccessibility", yes);
        }
        let _ = app.string("AXRole");
        app
    }

    fn set(&self, attribute: &str, value: &CFBoolean) {
        let name = CFString::from_str(attribute);
        // SAFETY: `name` and `value` are live CoreFoundation objects.
        unsafe { self.0.set_attribute_value(&name, value.as_ref()) };
    }

    pub fn copy(&self, attribute: &str) -> Option<CFRetained<CFType>> {
        let name = CFString::from_str(attribute);
        let mut value: *const CFType = ptr::null();
        // SAFETY: `value` is a valid pointer. On success it holds a retained object.
        let error = unsafe {
            self.0
                .copy_attribute_value(&name, NonNull::from(&mut value))
        };
        owned(error, value)
    }

    pub fn copy_with(&self, attribute: &str, parameter: &CFType) -> Option<CFRetained<CFType>> {
        let name = CFString::from_str(attribute);
        let mut value: *const CFType = ptr::null();
        // SAFETY: `value` is a valid pointer. On success it holds a retained object.
        let error = unsafe {
            self.0
                .copy_parameterized_attribute_value(&name, parameter, NonNull::from(&mut value))
        };
        owned(error, value)
    }

    pub fn string(&self, attribute: &str) -> Option<String> {
        let value = self.copy(attribute)?;
        text_of(&value)
    }

    pub fn element(&self, attribute: &str) -> Option<AxElement> {
        let value = self.copy(attribute)?;
        element_of(&value)
    }

    pub fn elements(&self, attribute: &str) -> Vec<AxElement> {
        self.copy(attribute)
            .map(|value| elements(&value))
            .unwrap_or_default()
    }

    /// A rectangle in screen coordinates, with the origin at the top left of the main display and y down. A
    /// rectangle with no area is nothing.
    pub fn rect(&self, attribute: &str) -> Option<Rect> {
        let value = self.copy(attribute)?;
        rect(&value)
    }

    pub fn range(&self, attribute: &str) -> Option<TextRange> {
        let value = self.copy(attribute)?;
        let value = value.downcast_ref::<AXValue>()?;
        let mut range = CFRange {
            location: 0,
            length: 0,
        };
        // SAFETY: `range` is a valid `CFRange`, the type asked for.
        let ok = unsafe {
            value.value(
                AXValueType::CFRange,
                NonNull::from(&mut range).cast::<core::ffi::c_void>(),
            )
        };
        ok.then(|| TextRange {
            location: u32::try_from(range.location).unwrap_or(u32::MAX),
            length: u32::try_from(range.length).unwrap_or(u32::MAX),
        })
    }

    /// Where the text at UTF-16 offsets `location..location + length` of the element's own text is drawn.
    pub fn bounds_for_range(&self, location: u32, length: u32) -> Option<Rect> {
        let mut range = CFRange {
            location: location as isize,
            length: length as isize,
        };
        // SAFETY: `range` is a valid `CFRange`, the type asked for.
        let parameter = unsafe {
            AXValue::new(
                AXValueType::CFRange,
                NonNull::from(&mut range).cast::<core::ffi::c_void>(),
            )
        }?;
        let value = self.copy_with("AXBoundsForRange", parameter.as_ref())?;
        rect(&value)
    }

    pub fn scroll_to_visible(&self) {
        let action = CFString::from_str("AXScrollToVisible");
        // SAFETY: `action` is a live string.
        unsafe { self.0.perform_action(&action) };
    }

    /// The text a browser renders for the element. Chromium exposes the range as a plain attribute, WebKit as a
    /// parameterized one.
    fn rendered_text(&self) -> Option<String> {
        let range = self
            .copy("AXTextMarkerRangeForUIElement")
            .or_else(|| self.copy_with("AXTextMarkerRangeForUIElement", self.0.as_ref()))?;
        let value = self.copy_with("AXStringForTextMarkerRange", &range)?;
        text_of(&value)
    }
}

/// An attribute value the call returned, or none when the call failed.
fn owned(error: AXError, value: *const CFType) -> Option<CFRetained<CFType>> {
    if error != AXError::Success {
        return None;
    }
    // SAFETY: A successful copy returns a retained, non-null object.
    NonNull::new(value.cast_mut()).map(|value| unsafe { CFRetained::from_raw(value) })
}

pub fn text_of(value: &CFType) -> Option<String> {
    value.downcast_ref::<CFString>().map(ToString::to_string)
}

pub fn element_of(value: &CFType) -> Option<AxElement> {
    let element = value.downcast_ref::<AXUIElement>()?;
    Some(AxElement(element.retain()))
}

fn elements(value: &CFType) -> Vec<AxElement> {
    let Some(array) = value.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    // SAFETY: Every attribute that holds an array holds CoreFoundation objects.
    let array = unsafe { array.cast_unchecked::<CFType>() };
    array
        .iter()
        .filter_map(|value| element_of(&value))
        .collect()
}

pub fn rect(value: &CFType) -> Option<Rect> {
    let value = value.downcast_ref::<AXValue>()?;
    let mut rect = CGRect::default();
    // SAFETY: `rect` is a valid `CGRect`, the type asked for.
    let ok = unsafe {
        value.value(
            AXValueType::CGRect,
            NonNull::from(&mut rect).cast::<core::ffi::c_void>(),
        )
    };
    (ok && rect.size.width > 0.0 && rect.size.height > 0.0).then_some(Rect {
        x: rect.origin.x,
        y: rect.origin.y,
        width: rect.size.width,
        height: rect.size.height,
    })
}

impl Element for AxElement {
    fn attributes(&self) -> Attributes<Self> {
        let names = ["AXRole", "AXSubrole", "AXValue", "AXChildren"].map(CFString::from_str);
        let names = CFArray::from_retained_objects(&names);
        let mut values: *const CFArray = ptr::null();
        // SAFETY: `values` is a valid pointer. On success it holds a retained array.
        let error = unsafe {
            self.0.copy_multiple_attribute_values(
                names.as_opaque(),
                AXCopyMultipleAttributeOptions::empty(),
                NonNull::from(&mut values),
            )
        };
        let values = (error == AXError::Success)
            .then(|| NonNull::new(values.cast_mut()))
            .flatten()
            // SAFETY: A successful copy returns a retained array.
            .map(|values| unsafe { CFRetained::from_raw(values) });
        // A missing attribute comes back as an error value, which no cast matches.
        let at = |index: usize| {
            values
                .as_ref()
                // SAFETY: The array holds CoreFoundation objects.
                .and_then(|values| unsafe { values.cast_unchecked::<CFType>() }.get(index))
        };
        Attributes {
            role: at(0).and_then(|value| text_of(&value)),
            subrole: at(1).and_then(|value| text_of(&value)),
            value: at(2).and_then(|value| text_of(&value)),
            children: at(3).map(|value| elements(&value)).unwrap_or_default(),
        }
    }

    fn description(&self) -> Description {
        Description {
            role_description: self.string("AXRoleDescription").unwrap_or_default(),
            classes: self
                .copy("AXDOMClassList")
                .and_then(|value| {
                    let array = value.downcast_ref::<CFArray>()?;
                    // SAFETY: A class list holds CoreFoundation objects.
                    let array = unsafe { array.cast_unchecked::<CFType>() };
                    Some(array.iter().filter_map(|class| text_of(&class)).collect())
                })
                .unwrap_or_default(),
        }
    }

    fn rendered(&self) -> Option<String> {
        self.rendered_text()
    }

    fn column_headers(&self) -> u32 {
        self.elements("AXColumnHeaderUIElements").len() as u32
    }

    fn url(&self) -> Option<String> {
        let value = self.copy("AXURL")?;
        url_of(&value)
    }

    fn hash_code(&self) -> u64 {
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        let value: &CFType = self.0.as_ref();
        value.hash(&mut hasher);
        hasher.finish()
    }

    fn same(&self, other: &Self) -> bool {
        let (a, b): (&CFType, &CFType) = (self.0.as_ref(), other.0.as_ref());
        a == b
    }
}

pub fn url_of(value: &CFType) -> Option<String> {
    value
        .downcast_ref::<CFURL>()
        .map(|url| url.string().to_string())
}
