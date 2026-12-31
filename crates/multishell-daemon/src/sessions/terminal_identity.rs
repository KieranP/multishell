//! What a session's programs are told their terminal is;
//! docs/design/terminals/sessions.md says why it is Ghostty.

use libghostty_vt::effect::{
    ConformanceLevel, DeviceAttributeFeature, DeviceAttributes, DeviceType,
    PrimaryDeviceAttributes, SecondaryDeviceAttributes, TertiaryDeviceAttributes,
};

/// The integration writes its marks only where the terminal names itself so.
pub(super) const TERM_PROGRAM: &str = "ghostty";
/// Ghostty's own at the commit the library is built from, which the library
/// does not say: it gives its own version alone.
pub(super) const TERM_PROGRAM_VERSION: &str = "1.4.1-dev";
/// The two as XTVERSION answers them.
pub(super) const NAME_AND_VERSION: &str = "ghostty 1.4.1-dev";

const WITH_CLIPBOARD: PrimaryDeviceAttributes = PrimaryDeviceAttributes::new(
    ConformanceLevel::VT220,
    &[
        DeviceAttributeFeature::ANSI_COLOR,
        DeviceAttributeFeature::CLIPBOARD,
    ],
);
const WITHOUT_CLIPBOARD: PrimaryDeviceAttributes = PrimaryDeviceAttributes::new(
    ConformanceLevel::VT220,
    &[DeviceAttributeFeature::ANSI_COLOR],
);

/// As Ghostty's app answers, whose firmware version is 10 whatever its own is.
pub(super) fn device_attributes(takes_clipboard_writes: bool) -> DeviceAttributes {
    DeviceAttributes {
        primary: if takes_clipboard_writes {
            WITH_CLIPBOARD
        } else {
            WITHOUT_CLIPBOARD
        },
        secondary: SecondaryDeviceAttributes {
            device_type: DeviceType::VT220,
            firmware_version: 10,
            rom_cartridge: 0,
        },
        tertiary: TertiaryDeviceAttributes::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_reads_one_version_wherever_it_looks() {
        assert_eq!(
            NAME_AND_VERSION,
            format!("{TERM_PROGRAM} {TERM_PROGRAM_VERSION}")
        );
    }
}
