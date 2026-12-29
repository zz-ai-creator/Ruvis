#![windows_subsystem="windows"]
#[path="../../../layers.rs"] mod layers;
slint::slint! {
import { Button } from "std-widgets.slint";
export component Panel inherits Window {
    title:"Vaymuu UI Lab  /  Slint";
    width:840px; height:640px; background:#fff;default-font-family:"Segoe UI";default-font-size:14px;
    callback apply(int);
    in property<int> count;
    in property<string> renderer;
    Text{x:32px;y:0px;height:64px;text:"Vaymuu   /   UI Lab";font-size:20px;font-weight:600;color:#19283f;}
    Text{x:580px;y:0px;width:188px;horizontal-alignment:right;height:64px;text:"Updates   "+root.count;color:#19283f;}
    Rectangle{x:784px;y:20px;width:24px;height:24px;border-radius:5px;background:mod(root.count,2)==1 ? #14b878 : #1165cc;}
    Button{x:32px;y:76px;width:96px;height:32px;text:"Edit row";clicked=>{root.apply(0);}}
    Button{x:144px;y:76px;width:96px;height:32px;text:"Batch edit";clicked=>{root.apply(1);}}
    Button{x:256px;y:76px;width:96px;height:32px;text:"Scroll +1";clicked=>{root.apply(2);}}
    Button{x:368px;y:76px;width:96px;height:32px;text:"Reset";clicked=>{root.apply(3);}}
    Rectangle{y:120px;width:840px;height:36px;background:#e1edfc;
        Text{x:32px;height:36px;text:"LAYER   /   240";color:#19283f;}
        Text{x:384px;height:36px;text:"POSITION";color:#19283f;}
        Text{x:656px;height:36px;text:"OPACITY";color:#19283f;}
    }
    in property<string> layer0;
    in property<string> position0;
    in property<string> alpha0;
    Rectangle{y:156px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer0;color:#19283f;}
        Text{x:384px;height:36px;text:root.position0;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha0;color:#19283f;}
    }
    in property<string> layer1;
    in property<string> position1;
    in property<string> alpha1;
    Rectangle{y:192px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer1;color:#19283f;}
        Text{x:384px;height:36px;text:root.position1;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha1;color:#19283f;}
    }
    in property<string> layer2;
    in property<string> position2;
    in property<string> alpha2;
    Rectangle{y:228px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer2;color:#19283f;}
        Text{x:384px;height:36px;text:root.position2;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha2;color:#19283f;}
    }
    in property<string> layer3;
    in property<string> position3;
    in property<string> alpha3;
    Rectangle{y:264px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer3;color:#19283f;}
        Text{x:384px;height:36px;text:root.position3;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha3;color:#19283f;}
    }
    in property<string> layer4;
    in property<string> position4;
    in property<string> alpha4;
    Rectangle{y:300px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer4;color:#19283f;}
        Text{x:384px;height:36px;text:root.position4;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha4;color:#19283f;}
    }
    in property<string> layer5;
    in property<string> position5;
    in property<string> alpha5;
    Rectangle{y:336px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer5;color:#19283f;}
        Text{x:384px;height:36px;text:root.position5;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha5;color:#19283f;}
    }
    in property<string> layer6;
    in property<string> position6;
    in property<string> alpha6;
    Rectangle{y:372px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer6;color:#19283f;}
        Text{x:384px;height:36px;text:root.position6;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha6;color:#19283f;}
    }
    in property<string> layer7;
    in property<string> position7;
    in property<string> alpha7;
    Rectangle{y:408px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer7;color:#19283f;}
        Text{x:384px;height:36px;text:root.position7;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha7;color:#19283f;}
    }
    in property<string> layer8;
    in property<string> position8;
    in property<string> alpha8;
    Rectangle{y:444px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer8;color:#19283f;}
        Text{x:384px;height:36px;text:root.position8;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha8;color:#19283f;}
    }
    in property<string> layer9;
    in property<string> position9;
    in property<string> alpha9;
    Rectangle{y:480px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer9;color:#19283f;}
        Text{x:384px;height:36px;text:root.position9;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha9;color:#19283f;}
    }
    in property<string> layer10;
    in property<string> position10;
    in property<string> alpha10;
    Rectangle{y:516px;width:840px;height:36px;background:#ffffff;
        Text{x:32px;height:36px;text:root.layer10;color:#19283f;}
        Text{x:384px;height:36px;text:root.position10;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha10;color:#19283f;}
    }
    in property<string> layer11;
    in property<string> position11;
    in property<string> alpha11;
    Rectangle{y:552px;width:840px;height:36px;background:#f4f7fb;
        Text{x:32px;height:36px;text:root.layer11;color:#19283f;}
        Text{x:384px;height:36px;text:root.position11;color:#19283f;}
        Text{x:656px;height:36px;text:root.alpha11;color:#19283f;}
    }
    Text{x:32px;y:588px;height:52px;text:"12 visible layers    /    36 values";color:#48617c;}
    Text{x:470px;y:588px;width:338px;horizontal-alignment:right;height:52px;text:root.renderer;color:#48617c;}
}
}
fn refresh(ui:&Panel, data:&layers::Layers) {
    ui.set_count(data.seq as i32);
    eprintln!("update {}",data.seq);
    let [a,b,c]=data.row(0);ui.set_layer0(a.into());ui.set_position0(b.into());ui.set_alpha0(c.into());
    let [a,b,c]=data.row(1);ui.set_layer1(a.into());ui.set_position1(b.into());ui.set_alpha1(c.into());
    let [a,b,c]=data.row(2);ui.set_layer2(a.into());ui.set_position2(b.into());ui.set_alpha2(c.into());
    let [a,b,c]=data.row(3);ui.set_layer3(a.into());ui.set_position3(b.into());ui.set_alpha3(c.into());
    let [a,b,c]=data.row(4);ui.set_layer4(a.into());ui.set_position4(b.into());ui.set_alpha4(c.into());
    let [a,b,c]=data.row(5);ui.set_layer5(a.into());ui.set_position5(b.into());ui.set_alpha5(c.into());
    let [a,b,c]=data.row(6);ui.set_layer6(a.into());ui.set_position6(b.into());ui.set_alpha6(c.into());
    let [a,b,c]=data.row(7);ui.set_layer7(a.into());ui.set_position7(b.into());ui.set_alpha7(c.into());
    let [a,b,c]=data.row(8);ui.set_layer8(a.into());ui.set_position8(b.into());ui.set_alpha8(c.into());
    let [a,b,c]=data.row(9);ui.set_layer9(a.into());ui.set_position9(b.into());ui.set_alpha9(c.into());
    let [a,b,c]=data.row(10);ui.set_layer10(a.into());ui.set_position10(b.into());ui.set_alpha10(c.into());
    let [a,b,c]=data.row(11);ui.set_layer11(a.into());ui.set_position11(b.into());ui.set_alpha11(c.into());
}
fn main(){
    let renderer=std::env::args().nth(1).unwrap_or_else(||"skia-software".to_string());
    slint::BackendSelector::new().backend_name("winit".into()).renderer_name(renderer.clone()).select().unwrap();
    let ui=Panel::new().unwrap();
    ui.set_renderer(format!("Slint    ·    {renderer}").into());
    let weak=ui.as_weak();
    let data=std::cell::RefCell::new(layers::Layers::default());
    refresh(&ui,&data.borrow());
    ui.on_apply(move |op|{
        let mut d=data.borrow_mut();
        d.change(op as u8);
        refresh(&weak.unwrap(),&d);
    });
    ui.run().unwrap();
}
