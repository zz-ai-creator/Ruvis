#![windows_subsystem = "windows"]
#[path = "../../layers.rs"]
mod layers;
slint::slint! {
import { Button } from "std-widgets.slint";
export component Panel inherits Window {
    title:"Vaymuu UI Lab  /  Slint";
    width:1120px; height:800px; background:#fff;default-font-family:"Segoe UI";default-font-size:14px;
    callback apply(int);
    in property<int> count;
    in property<string> renderer;
    Text{x:32px;y:0px;height:64px;text:"Vaymuu   /   UI Lab";font-size:20px;font-weight:600;color:#19283f;}
    Text{x:860px;y:0px;width:188px;horizontal-alignment:right;height:64px;text:"Updates   "+root.count;color:#19283f;}
    Rectangle{x:1064px;y:20px;width:24px;height:24px;border-radius:5px;background:mod(root.count,2)==1 ? #14b878 : #1165cc;}
    Button{x:32px;y:76px;width:96px;height:32px;text:"Edit row";clicked=>{root.apply(0);}}
    Button{x:144px;y:76px;width:96px;height:32px;text:"Batch edit";clicked=>{root.apply(1);}}
    Button{x:256px;y:76px;width:96px;height:32px;text:"Scroll +1";clicked=>{root.apply(2);}}
    Button{x:368px;y:76px;width:96px;height:32px;text:"Reset";clicked=>{root.apply(3);}}
    in property<string> layer0;
    in property<string> position0;
    in property<string> alpha0;
    in property<string> layer1;
    in property<string> position1;
    in property<string> alpha1;
    in property<string> layer2;
    in property<string> position2;
    in property<string> alpha2;
    in property<string> layer3;
    in property<string> position3;
    in property<string> alpha3;
    in property<string> layer4;
    in property<string> position4;
    in property<string> alpha4;
    in property<string> layer5;
    in property<string> position5;
    in property<string> alpha5;
    in property<string> layer6;
    in property<string> position6;
    in property<string> alpha6;
    in property<string> layer7;
    in property<string> position7;
    in property<string> alpha7;
    in property<string> layer8;
    in property<string> position8;
    in property<string> alpha8;
    in property<string> layer9;
    in property<string> position9;
    in property<string> alpha9;
    in property<string> layer10;
    in property<string> position10;
    in property<string> alpha10;
    in property<string> layer11;
    in property<string> position11;
    in property<string> alpha11;
 Rectangle{x:20px;y:128px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer0;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 0,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position0;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha0;color:#19283f;}
 }
 }

 Rectangle{x:294px;y:128px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#a3ead6,#e2fbf5);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer1;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 5,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position1;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha1;color:#19283f;}
 }
 }

 Rectangle{x:568px;y:128px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#cbb4fb,#ffe3ef);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer2;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 10,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position2;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha2;color:#19283f;}
 }
 }

 Rectangle{x:842px;y:128px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer3;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 15,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position3;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha3;color:#19283f;}
 }
 }

 Rectangle{x:20px;y:294px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#a3ead6,#e2fbf5);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer4;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 20,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position4;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha4;color:#19283f;}
 }
 }

 Rectangle{x:294px;y:294px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#cbb4fb,#ffe3ef);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer5;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 25,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position5;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha5;color:#19283f;}
 }
 }

 Rectangle{x:568px;y:294px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer6;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 30,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position6;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha6;color:#19283f;}
 }
 }

 Rectangle{x:842px;y:294px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#a3ead6,#e2fbf5);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer7;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 35,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position7;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha7;color:#19283f;}
 }
 }

 Rectangle{x:20px;y:460px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#cbb4fb,#ffe3ef);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer8;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 40,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position8;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha8;color:#19283f;}
 }
 }

 Rectangle{x:294px;y:460px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer9;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 45,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position9;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha9;color:#19283f;}
 }
 }

 Rectangle{x:568px;y:460px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#a3ead6,#e2fbf5);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer10;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 50,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position10;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha10;color:#19283f;}
 }
 }

 Rectangle{x:842px;y:460px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#cbb4fb,#ffe3ef);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer11;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 55,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position11;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha11;color:#19283f;}
 }
 }

 Rectangle{x:20px;y:626px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer0;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 60,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position0;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha0;color:#19283f;}
 }
 }

 Rectangle{x:294px;y:626px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#a3ead6,#e2fbf5);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer1;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 65,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position1;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha1;color:#19283f;}
 }
 }

 Rectangle{x:568px;y:626px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#cbb4fb,#ffe3ef);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer2;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 70,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position2;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha2;color:#19283f;}
 }
 }

 Rectangle{x:842px;y:626px;width:258px;height:150px;border-radius:14px;
 background:@linear-gradient(90deg,#96cafa,#e2f5ff);drop-shadow-color:#7b8eac;drop-shadow-offset-x:2px;drop-shadow-offset-y:4px;drop-shadow-blur:12px;
 Text{x:12px;y:12px;height:20px;text:root.layer3;color:#19283f;}
 for k in 24: Rectangle{x:12px + k*9px;y:65px - self.height/2;width:6px;height:6px + mod(k*7 + 75,13)*4px;background:#28589a;border-radius:3px;}
 Rectangle{x:12px;y:98px;width:234px;height:36px;border-radius:8px;backdrop-blur:6px;background:#ffffff73;
 Text{x:8px;height:36px;text:root.position3;color:#19283f;}
 Text{x:160px;width:66px;height:36px;horizontal-alignment:right;text:root.alpha3;color:#19283f;}
 }
 }

}
}
fn refresh(ui: &Panel, data: &layers::Layers) {
    ui.set_count(data.seq as i32);
    eprintln!("update {}", data.seq);
    let [a, b, c] = data.row(0);
    ui.set_layer0(a.into());
    ui.set_position0(b.into());
    ui.set_alpha0(c.into());
    let [a, b, c] = data.row(1);
    ui.set_layer1(a.into());
    ui.set_position1(b.into());
    ui.set_alpha1(c.into());
    let [a, b, c] = data.row(2);
    ui.set_layer2(a.into());
    ui.set_position2(b.into());
    ui.set_alpha2(c.into());
    let [a, b, c] = data.row(3);
    ui.set_layer3(a.into());
    ui.set_position3(b.into());
    ui.set_alpha3(c.into());
    let [a, b, c] = data.row(4);
    ui.set_layer4(a.into());
    ui.set_position4(b.into());
    ui.set_alpha4(c.into());
    let [a, b, c] = data.row(5);
    ui.set_layer5(a.into());
    ui.set_position5(b.into());
    ui.set_alpha5(c.into());
    let [a, b, c] = data.row(6);
    ui.set_layer6(a.into());
    ui.set_position6(b.into());
    ui.set_alpha6(c.into());
    let [a, b, c] = data.row(7);
    ui.set_layer7(a.into());
    ui.set_position7(b.into());
    ui.set_alpha7(c.into());
    let [a, b, c] = data.row(8);
    ui.set_layer8(a.into());
    ui.set_position8(b.into());
    ui.set_alpha8(c.into());
    let [a, b, c] = data.row(9);
    ui.set_layer9(a.into());
    ui.set_position9(b.into());
    ui.set_alpha9(c.into());
    let [a, b, c] = data.row(10);
    ui.set_layer10(a.into());
    ui.set_position10(b.into());
    ui.set_alpha10(c.into());
    let [a, b, c] = data.row(11);
    ui.set_layer11(a.into());
    ui.set_position11(b.into());
    ui.set_alpha11(c.into());
}
fn main() {
    let renderer = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "skia-software".to_string());
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name(renderer.clone())
        .select()
        .unwrap();
    let ui = Panel::new().unwrap();
    ui.set_renderer(format!("Slint    ·    {renderer}").into());
    let weak = ui.as_weak();
    let data = std::cell::RefCell::new(layers::Layers::default());
    refresh(&ui, &data.borrow());
    ui.on_apply(move |op| {
        let mut d = data.borrow_mut();
        d.change(op as u8);
        refresh(&weak.unwrap(), &d);
    });
    ui.run().unwrap();
}
