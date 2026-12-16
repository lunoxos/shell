use gtk4::{gdk, glib, graphene, prelude::*, subclass::prelude::*};

mod imp {
    use super::*;
    use std::cell::OnceCell;

    #[derive(Default)]
    pub struct Tiled {
        pub texture: OnceCell<gdk::Texture>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tiled {
        const NAME: &'static str = "LushellTiledPaintable";
        type Type = super::Tiled;
        type Interfaces = (gdk::Paintable,);
    }

    impl ObjectImpl for Tiled {}

    impl PaintableImpl for Tiled {
        fn flags(&self) -> gdk::PaintableFlags {
            gdk::PaintableFlags::SIZE | gdk::PaintableFlags::CONTENTS
        }

        fn snapshot(&self, snapshot: &gdk::Snapshot, width: f64, height: f64) {
            let (Some(texture), Some(snapshot)) = (self.texture.get(), snapshot.downcast_ref::<gtk4::Snapshot>()) else {
                return;
            };
            let tile = graphene::Rect::new(0.0, 0.0, texture.width() as f32, texture.height() as f32);
            snapshot.push_repeat(&graphene::Rect::new(0.0, 0.0, width as f32, height as f32), Some(&tile));
            texture.snapshot(snapshot, tile.width() as f64, tile.height() as f64);
            snapshot.pop();
        }
    }
}

glib::wrapper! {
    pub struct Tiled(ObjectSubclass<imp::Tiled>) @implements gdk::Paintable;
}

impl Tiled {
    pub fn new(texture: gdk::Texture) -> Self {
        let tiled: Self = glib::Object::new();
        let _ = tiled.imp().texture.set(texture);
        tiled
    }
}
