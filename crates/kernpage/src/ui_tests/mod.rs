//! UI tests: drive the real editor UI headless with egui_kittest (mouse and keyboard events,
//! one frame per event) and assert on the document model and on what the canvas painted.
//!
//! Layout: `support` is the harness and input helpers; one module per area of the UI
//! (see docs/testing/UI-TEST-PLAN.md).

mod backstage;
mod caps;
mod demo;
mod canvas_mouse;
mod caption;
mod char_spacing;
mod data;
mod ribbon_contextual;
mod ribbon_other;
mod autorecover;
mod documents;
mod linked_frames;
mod linked_text;
mod logo;
mod master_edit;
mod masters;
mod idle;
mod lists;
mod poster_text;
mod text_margins;
mod dropcap;
mod script;
mod page_setup;
mod repeat;
mod view_chrome;
mod ribbon_home;
mod shortcuts;
mod styles;
mod support;
mod tables;
mod update_notice;
mod username;
mod text_edit;
mod text_valign;
mod theme;
mod page_background;
mod page_numbers;
mod properties;
mod ruler_guides;
mod spread_sides;
mod spread_view;
