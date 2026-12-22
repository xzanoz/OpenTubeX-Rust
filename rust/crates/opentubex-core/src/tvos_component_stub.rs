//! Port of `src/tvos/stubs/component.js`.
//!
//! Caller boundary: module resolution that swaps real Vue components for
//! this stub, and any rendering, stay with the caller. The tvOS core
//! never renders the components shared modules import, so the stub is an
//! empty definition: no name, no props, no template. No JS unit test
//! covers it; the tests follow the source.

/// The empty component definition the stub exports as its default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ComponentStub {
    /// Declared prop names; the stub declares none.
    pub props: &'static [&'static str],
    /// Template markup; the stub has none.
    pub template: Option<&'static str>,
}

/// The stub definition, exactly as exported (`{}` in JS).
pub fn component_stub() -> ComponentStub {
    ComponentStub {
        props: &[],
        template: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stub_declares_nothing() {
        let stub = component_stub();
        assert!(stub.props.is_empty());
        assert!(stub.template.is_none());
        assert_eq!(stub, ComponentStub::default());
    }
}
