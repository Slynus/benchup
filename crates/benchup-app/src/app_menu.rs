use super::{BenchUpApp, egui};
use egui::menu::MenuState;
use egui::{Id, Key, PointerButton, Popup, PopupCloseBehavior, Response, Ui};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuPress {
    Held,
    Released,
}

impl MenuPress {
    fn id() -> Id {
        Id::unique("app_bar_menu_press_in_popup")
    }

    fn in_popup(ctx: &egui::Context) -> Option<Self> {
        ctx.data(|data| data.get_temp(Self::id()))
    }
}

pub(super) trait MenuItemResponse {
    fn menu_press_target(&self) -> Option<MenuPress>;

    fn menu_activated(&self) -> bool;
}

impl MenuItemResponse for Response {
    fn menu_press_target(&self) -> Option<MenuPress> {
        let press = MenuPress::in_popup(&self.ctx)?;
        let targeted = self.visible() && self.enabled() && self.container_contains_pointer();
        if targeted && press == MenuPress::Held {
            self.ctx.highlight_widget(self.id);
        }
        if self.highlighted() != (targeted && press == MenuPress::Held) {
            self.ctx.request_repaint();
        }
        targeted.then_some(press)
    }

    fn menu_activated(&self) -> bool {
        self.clicked() || self.menu_press_target() == Some(MenuPress::Released)
    }
}

pub(super) fn show_main_menu(response: &Response, content: impl FnOnce(&mut Ui)) {
    let ctx = &response.ctx;
    let popup_id = Popup::default_response_id(response);
    let held_id = popup_id.with("primary_held");
    let was_held = ctx.data(|data| data.get_temp::<bool>(held_id).unwrap_or(false));
    let primary = PointerButton::Primary;
    let (pressed, released, down, click) = ctx.input(|input| {
        if !input.focused || input.key_pressed(Key::Escape) {
            return (false, false, false, false);
        }
        let pointer = &input.pointer;
        (
            pointer.button_pressed(primary),
            pointer.button_released(primary),
            pointer.button_down(primary),
            pointer.any_click(),
        )
    });
    let started = pressed && response.is_pointer_button_down_on();
    let held = down && (started || was_held);
    ctx.data_mut(|data| data.insert_temp(held_id, held));

    let clicked = response.clicked();
    // egui can award a click to the button just beyond its rectangle.
    let released_on_button =
        clicked || (was_held && released && response.container_contains_pointer());
    let press = if was_held && released && !released_on_button {
        Some(MenuPress::Released)
    } else {
        held.then_some(MenuPress::Held)
    };

    let popup = Popup::menu(response)
        .open_memory((started || clicked).then_some(egui::SetOpenCommand::Bool(true)))
        // Check the whole menu tree for outside clicks after its submenus have been shown.
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .style(BenchUpApp::menu_style)
        .show(|ui| {
            if let Some(press) = press {
                ui.data_mut(|data| data.insert_temp(MenuPress::id(), press));
            }
            content(ui);
            ui.data_mut(|data| data.remove::<MenuPress>(MenuPress::id()));
        });

    if popup.is_some() && !released_on_button && (click || press == Some(MenuPress::Released)) {
        let pointer_layer = ctx
            .input(|input| input.pointer.interact_pos())
            .and_then(|pos| ctx.layer_id_at(pos));
        let mut menu_id = popup_id;
        loop {
            if pointer_layer == Some(egui::LayerId::new(egui::Order::Foreground, menu_id)) {
                return;
            }
            let Some(submenu_id) = MenuState::from_id(ctx, menu_id, |state| state.open_item) else {
                break;
            };
            menu_id = submenu_id;
        }
        Popup::close_id(ctx, popup_id);
    }
}

pub(super) fn show_section(ui: &mut Ui, title: &str, content: impl FnOnce(&mut Ui)) {
    ui.menu_button(title, content).response.menu_press_target();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_ui::ContextExt as _;

    #[test]
    fn a_menu_button_click_can_release_just_past_either_side() {
        for side in [-1., 1.] {
            let ctx = egui::Context::default();
            let frame = |time, events| {
                let mut button = None;
                ctx.run_test_ui(
                    egui::RawInput {
                        time: Some(time),
                        events,
                        ..Default::default()
                    },
                    |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(16.);
                            let response = ui.add(
                                egui::Button::new("Menu").sense(egui::Sense::click_and_drag()),
                            );
                            show_main_menu(&response, |ui| {
                                ui.label("File");
                            });
                            button = Some(response);
                        });
                    },
                );
                button.unwrap()
            };
            let button = frame(0., vec![]);
            let popup_id = Popup::default_response_id(&button);
            let edge = button.interact_rect.center()
                + egui::vec2(side * button.interact_rect.width() / 2., 0.);
            let pointer = |pos, pressed| {
                vec![
                    egui::Event::PointerMoved(pos),
                    egui::Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: egui::Modifiers::NONE,
                    },
                ]
            };

            frame(0.01, pointer(edge - egui::vec2(side, 0.), true));
            assert!(Popup::is_id_open(&ctx, popup_id));
            let button = frame(0.02, pointer(edge + egui::vec2(side, 0.), false));
            assert!(button.clicked_by(PointerButton::Primary));
            assert!(!button.container_contains_pointer());
            assert!(Popup::is_id_open(&ctx, popup_id));
        }
    }
}
