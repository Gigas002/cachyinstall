use super::props;
use crate::screens::wizard::fields::{FieldId, Page};
use crate::screens::wizard::{Edit, EditTarget};
use crate::testing::ready;

#[test]
fn typing_status_or_help_then_the_keys() {
    let mut w = ready(true);
    w.go(Page::User);
    w.edit = Some(Edit {
        target: EditTarget::Field(FieldId::Password),
        buffer: "abc".into(),
        secret: true,
    });
    let p = props(&w);
    assert_eq!(p.first.to_string(), " edit:  ***_");
    assert_eq!(p.keys, "Enter done  Esc cancel  Ctrl-U clear");

    w.edit = None;
    w.status = Some(("saved".into(), false));
    assert_eq!(props(&w).first.to_string(), " saved");

    w.status = None;
    w.go(Page::Packages);
    let p = props(&w);
    assert_eq!(p.first.to_string(), " ");
    assert!(p.keys.starts_with("Left/Right panes"));
}
