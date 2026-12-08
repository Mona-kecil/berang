use anyhow::{Result, ensure};
use berang_text::page::start::{Rect, Start, StartPoint, TextRange};
use windows::Win32::Foundation::{E_POINTER, HWND, RECT};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::{
    SafeArrayAccessData, SafeArrayDestroy, SafeArrayGetLBound, SafeArrayGetUBound,
    SafeArrayUnaccessData,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::core::Interface;

use super::pixels;
use super::roles::{Control, Landmark};
use super::source::{CachedNode, Properties};
use crate::platform::ax::layout::Measure;

const MAX_TEXT: i32 = 2_000_000;

pub struct Apartment;

impl Apartment {
    pub fn enter() -> Result<Self> {
        // This worker owns the COM apartment and does not create windows.
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
        Ok(Self)
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

pub struct Automation {
    cache: IUIAutomationCacheRequest,
    client: IUIAutomation,
    _apartment: Apartment,
}

impl Automation {
    pub fn connect() -> Result<Self> {
        let apartment = Apartment::enter()?;
        unsafe {
            let client: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            let timeouts: IUIAutomation2 = client.cast()?;
            timeouts.SetConnectionTimeout(150)?;
            timeouts.SetTransactionTimeout(250)?;
            let cache = client.CreateCacheRequest()?;
            // Chromium's control view omits paragraph wrappers and the text children of links.
            cache.SetTreeFilter(&client.RawViewCondition()?)?;
            cache.SetTreeScope(TreeScope_Subtree)?;
            for property in [
                UIA_ControlTypePropertyId,
                UIA_NamePropertyId,
                UIA_AriaRolePropertyId,
                UIA_AriaPropertiesPropertyId,
                UIA_ClassNamePropertyId,
                UIA_FrameworkIdPropertyId,
                UIA_LandmarkTypePropertyId,
                UIA_HeadingLevelPropertyId,
                UIA_IsDialogPropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsTextPatternAvailablePropertyId,
                UIA_TableColumnHeadersPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            cache.AddPattern(UIA_TablePatternId)?;
            Ok(Self {
                cache,
                client,
                _apartment: apartment,
            })
        }
    }

    pub fn window(&self, hwnd: HWND) -> Result<Element> {
        Ok(Element(unsafe {
            self.client.ElementFromHandleBuildCache(hwnd, &self.cache)?
        }))
    }
}

#[derive(Clone)]
pub struct Element(IUIAutomationElement);

/// A rectangle with an area, as `Properties::bounds` says.
fn rect(value: RECT) -> Option<Rect> {
    (value.right > value.left && value.bottom > value.top).then_some(Rect {
        x: value.left.into(),
        y: value.top.into(),
        width: f64::from(value.right) - f64::from(value.left),
        height: f64::from(value.bottom) - f64::from(value.top),
    })
}

impl Element {
    /// Where the element is on screen now, in physical pixels.
    pub fn bounds(&self) -> Option<Rect> {
        unsafe { self.0.CurrentBoundingRectangle() }
            .ok()
            .and_then(rect)
    }

    pub fn text_pattern(&self) -> Option<IUIAutomationTextPattern> {
        unsafe { self.0.GetCurrentPatternAs(UIA_TextPatternId).ok() }
    }

    fn cached<T: for<'a> TryFrom<&'a VARIANT> + Default>(&self, property: UIA_PROPERTY_ID) -> T {
        unsafe { self.0.GetCachedPropertyValue(property) }
            .ok()
            .and_then(|value| T::try_from(&value).ok())
            .unwrap_or_default()
    }
}

impl CachedNode for Element {
    #[allow(
        non_upper_case_globals,
        reason = "Windows SDK names for UI Automation constants"
    )]
    fn properties(&self) -> Properties {
        unsafe {
            let control = match self.0.CachedControlType().unwrap_or_default() {
                UIA_WindowControlTypeId => Control::Window,
                UIA_DocumentControlTypeId => Control::Document,
                UIA_GroupControlTypeId | UIA_PaneControlTypeId | UIA_ListItemControlTypeId => {
                    Control::Group
                }
                UIA_TextControlTypeId => Control::Text,
                UIA_HyperlinkControlTypeId => Control::Link,
                UIA_ListControlTypeId => Control::List,
                UIA_TableControlTypeId | UIA_DataGridControlTypeId => Control::Table,
                UIA_EditControlTypeId => Control::Edit,
                UIA_ImageControlTypeId => Control::Image,
                UIA_AppBarControlTypeId
                | UIA_ButtonControlTypeId
                | UIA_CalendarControlTypeId
                | UIA_CheckBoxControlTypeId
                | UIA_ComboBoxControlTypeId
                | UIA_MenuBarControlTypeId
                | UIA_MenuControlTypeId
                | UIA_MenuItemControlTypeId
                | UIA_ProgressBarControlTypeId
                | UIA_RadioButtonControlTypeId
                | UIA_ScrollBarControlTypeId
                | UIA_SemanticZoomControlTypeId
                | UIA_SeparatorControlTypeId
                | UIA_SliderControlTypeId
                | UIA_SpinnerControlTypeId
                | UIA_SplitButtonControlTypeId
                | UIA_StatusBarControlTypeId
                | UIA_TabControlTypeId
                | UIA_TabItemControlTypeId
                | UIA_ThumbControlTypeId
                | UIA_TitleBarControlTypeId
                | UIA_ToolBarControlTypeId
                | UIA_ToolTipControlTypeId
                | UIA_TreeControlTypeId
                | UIA_TreeItemControlTypeId => Control::Widget,
                _ => Control::Other,
            };
            let aria = self.0.CachedAriaRole().unwrap_or_default().to_string();
            let classes = self.0.CachedClassName().unwrap_or_default().to_string();
            let offscreen = self
                .0
                .CachedIsOffscreen()
                .is_ok_and(|value| value.as_bool());
            let editor = !offscreen
                && matches!(control, Control::Document | Control::Edit)
                && self.cached::<bool>(UIA_IsTextPatternAvailablePropertyId)
                && match control {
                    Control::Document => {
                        aria.is_empty()
                            && self
                                .0
                                .CachedFrameworkId()
                                .is_ok_and(|value| value != "Chrome")
                    }
                    _ => {
                        classes.to_ascii_lowercase().starts_with("richedit")
                            || self.0.CachedAriaProperties().is_ok_and(|value| {
                                value
                                    .to_string()
                                    .split(';')
                                    .any(|part| part == "multiline=true")
                            })
                    }
                };
            Properties {
                control,
                aria,
                landmark: match UIA_LANDMARKTYPE_ID(self.cached(UIA_LandmarkTypePropertyId)) {
                    UIA_MainLandmarkTypeId => Landmark::Main,
                    UIA_NavigationLandmarkTypeId => Landmark::Navigation,
                    UIA_SearchLandmarkTypeId => Landmark::Search,
                    UIA_FormLandmarkTypeId => Landmark::Form,
                    _ => Landmark::Other,
                },
                name: self.0.CachedName().unwrap_or_default().to_string(),
                classes,
                bounds: self.0.CachedBoundingRectangle().ok().and_then(rect),
                offscreen,
                focused: self
                    .0
                    .CachedHasKeyboardFocus()
                    .is_ok_and(|value| value.as_bool()),
                password: self.0.CachedIsPassword().is_ok_and(|value| value.as_bool()),
                heading: self.cached::<i32>(UIA_HeadingLevelPropertyId) > HeadingLevel_None.0,
                dialog: self.cached(UIA_IsDialogPropertyId),
                editor,
            }
        }
    }

    fn children(&self) -> Result<Vec<Self>> {
        unsafe {
            let children = match self.0.GetCachedChildren() {
                Ok(children) => children,
                Err(error) if error.code() == E_POINTER => return Ok(Vec::new()),
                Err(error) => return Err(error.into()),
            };
            let count = children.Length()?;
            ensure!(
                (0..=30_000).contains(&count),
                "UI Automation node has too many children"
            );
            (0..count)
                .map(|index| Ok(Self(children.GetElement(index)?)))
                .collect()
        }
    }

    fn editor_text(&self) -> Option<String> {
        unsafe {
            let text = self
                .text_pattern()?
                .DocumentRange()
                .ok()?
                .GetText(MAX_TEXT)
                .ok()?;
            (text.len() < MAX_TEXT as usize).then(|| text.to_string())
        }
    }

    fn editor_ranges(&self) -> (Option<TextRange>, Option<TextRange>) {
        let Some(pattern) = self.text_pattern() else {
            return (None, None);
        };
        unsafe {
            let read = |range: IUIAutomationTextRange| {
                let prefix = pattern.DocumentRange().ok()?;
                prefix
                    .MoveEndpointByRange(
                        TextPatternRangeEndpoint_End,
                        &range,
                        TextPatternRangeEndpoint_Start,
                    )
                    .ok()?;
                let location = prefix.GetText(MAX_TEXT).ok()?.len() as u32;
                let length = range.GetText(MAX_TEXT).ok()?.len() as u32;
                Some(TextRange { location, length })
            };
            let visible = (|| {
                let ranges = pattern.GetVisibleRanges().ok()?;
                let first = ranges.GetElement(0).ok()?;
                let count = ranges.Length().ok()?;
                if count > 1 {
                    let last = ranges.GetElement(count - 1).ok()?;
                    first
                        .MoveEndpointByRange(
                            TextPatternRangeEndpoint_End,
                            &last,
                            TextPatternRangeEndpoint_End,
                        )
                        .ok()?;
                }
                read(first)
            })();
            let selected = pattern
                .GetSelection()
                .and_then(|ranges| ranges.GetElement(0))
                .ok()
                .and_then(read);
            (visible, selected)
        }
    }

    fn browser_start(&self, anchors: &[(u32, &Self)], visible: Option<u32>) -> Option<Start> {
        let pattern = self.text_pattern()?;
        unsafe {
            let start = TextPatternRangeEndpoint_Start;
            let block_at = |target: &IUIAutomationTextRange| {
                let (mut low, mut high) = (0, anchors.len());
                while low < high {
                    let mid = (low + high) / 2;
                    let (_, element) = anchors[mid];
                    let range = pattern.RangeFromChild(&element.0).ok()?;
                    if range.CompareEndpoints(start, target, start).ok()? <= 0 {
                        low = mid + 1;
                    } else {
                        high = mid;
                    }
                }
                anchors.get(low.saturating_sub(1)).map(|(index, _)| *index)
            };
            if let Ok(selection) = pattern
                .GetSelection()
                .and_then(|ranges| ranges.GetElement(0))
                && selection
                    .CompareEndpoints(start, &selection, TextPatternRangeEndpoint_End)
                    .is_ok_and(|order| order < 0)
                && let Some(block) = block_at(&selection)
            {
                return Some(Start {
                    block,
                    point: StartPoint::Selection,
                });
            }
            if visible.is_some() {
                return None;
            }
            let first_visible = pattern.GetVisibleRanges().ok()?.GetElement(0).ok()?;
            Some(Start {
                block: block_at(&first_visible)?,
                point: StartPoint::Screen,
            })
        }
    }

    fn column_headers(&self) -> u32 {
        unsafe {
            self.0
                .GetCachedPatternAs::<IUIAutomationTablePattern>(UIA_TablePatternId)
                .and_then(|table| table.GetCachedColumnHeaders())
                .and_then(|headers| headers.Length())
                .unwrap_or_default()
                .max(0) as u32
        }
    }
}

/// One run of a block, as UI Automation can say where its text is drawn. A browser's text is in nodes that the
/// document's text pattern gives a range for. An editor's is one range, the whole text, and the run's offsets are
/// into it. A window with no text pattern says only where the run's element is.
pub struct Piece {
    element: Option<Element>,
    pattern: Option<IUIAutomationTextPattern>,
    whole: bool,
}

impl Piece {
    pub fn new(
        element: Option<&Element>,
        pattern: Option<&IUIAutomationTextPattern>,
        whole: bool,
    ) -> Self {
        Self {
            element: element.cloned(),
            pattern: pattern.cloned(),
            whole,
        }
    }

    /// The `length` characters from `location` characters into the piece's text. UI Automation moves a range
    /// only by units, so the range is made empty at its start, and then its ends are moved there. A move that
    /// stops short means the text isn't where the page was read, so there is no range.
    fn range(&self, location: u32, length: u32) -> Option<IUIAutomationTextRange> {
        let pattern = self.pattern.as_ref()?;
        let from = i32::try_from(location).ok()?;
        let to = i32::try_from(location.checked_add(length)?).ok()?;
        let (start, end) = (TextPatternRangeEndpoint_Start, TextPatternRangeEndpoint_End);
        unsafe {
            let range = if self.whole {
                pattern.DocumentRange()
            } else {
                pattern.RangeFromChild(&self.element.as_ref()?.0)
            }
            .ok()?;
            range.MoveEndpointByRange(end, &range, start).ok()?;
            let moved = range.MoveEndpointByUnit(end, TextUnit_Character, to).ok()?;
            if moved != to {
                return None;
            }
            if from > 0 {
                let moved = range
                    .MoveEndpointByUnit(start, TextUnit_Character, from)
                    .ok()?;
                if moved != from {
                    return None;
                }
            }
            Some(range)
        }
    }

    /// Asks the app to scroll the text at `location` to the top of its view.
    pub fn scroll_to(&self, location: u32) {
        if let Some(range) = self.range(location, 1) {
            let _ = unsafe { range.ScrollIntoView(true) };
        }
    }
}

impl Measure for Piece {
    fn bounds_for_range(&self, location: u32, length: u32) -> Option<Rect> {
        if length == 0 {
            return None;
        }
        pixels::bounds(&rectangles(&self.range(location, length)?))
    }

    fn frame(&self) -> Option<Rect> {
        self.element.as_ref()?.bounds()
    }
}

/// `GetBoundingRectangles` fills a SAFEARRAY of doubles: `left, top, width, height` for each line of the range.
fn rectangles(range: &IUIAutomationTextRange) -> Vec<f64> {
    unsafe {
        let Ok(array) = range.GetBoundingRectangles() else {
            return Vec::new();
        };
        if array.is_null() {
            return Vec::new();
        }
        let values = (|| {
            let lower = SafeArrayGetLBound(array, 1).ok()?;
            let upper = SafeArrayGetUBound(array, 1).ok()?;
            let count = usize::try_from(upper.checked_sub(lower)?.checked_add(1)?).ok()?;
            let mut data = std::ptr::null_mut();
            SafeArrayAccessData(array, &mut data).ok()?;
            // SAFETY: the array holds `count` doubles, and stays locked until it is unaccessed.
            let values = std::slice::from_raw_parts(data.cast::<f64>(), count).to_vec();
            let _ = SafeArrayUnaccessData(array);
            Some(values)
        })();
        let _ = SafeArrayDestroy(array);
        values.unwrap_or_default()
    }
}
