#version 300 es
precision highp float;
precision highp int;
precision highp sampler2D;
in vec2 pixel;
flat in vec4 box;
flat in vec4 c0;
flat in vec4 c1;
flat in vec4 axis;
flat in vec4 radii;
flat in vec4 border;
flat in vec4 mode;
flat in vec4 data;
uniform sampler2D source;
uniform vec2 viewport;
out vec4 color;

vec4 normalizedCorners(vec4 edges,vec4 c) {
    vec2 size=edges.zw-edges.xy;
    float x=max(c.x+c.y,c.z+c.w), y=max(c.x+c.w,c.y+c.z);
    float f=1.;
    if(x>size.x && x>0.) f=min(f,size.x/x);
    if(y>size.y && y>0.) f=min(f,size.y/y);
    return c*max(0.,f);
}
float distanceToEdges(vec2 p,vec4 edges,vec4 corners) {
    if(any(notEqual(corners,corners.xxxx))) {
        vec4 c=normalizedCorners(edges,corners);
        vec4 gaps=vec4(p-edges.xy,edges.zw-p);
        float d=-min(min(gaps.x,gaps.y),min(gaps.z,gaps.w));
        vec4 u=c-gaps.xzzx, v=c-gaps.yyww;
        // Evaluate the four corner candidates together. Dynamic array indexing
        // inside this helper expands at every call site in the D3D compiler.
        vec4 r=sqrt(u*u+v*v)-c;
        r=mix(vec4(d),r,greaterThan(min(u,v),vec4(0.)));
        d=max(d,max(max(r.x,r.y),max(r.z,r.w)));
        return d;
    }
    vec2 halfSize = (edges.zw-edges.xy)*.5;
    vec2 q = p-edges.xy-halfSize;
    float r=min(corners.x,min(halfSize.x,halfSize.y));
    vec2 v=abs(q)-halfSize+r;
    return min(max(v.x,v.y),0.)+length(max(v,vec2(0.)))-r;
}
float distanceToBox(vec2 p){return distanceToEdges(p,box,radii);}
float shadowCoverage(float distancePx,float blur){
    if(blur==0.) return clamp(.5-distancePx,0.,1.);
    float x=abs(distancePx)*sqrt(2.)/blur;
    float t=1./(1.+.3275911*x);
    float tail=.5*t*(.2548296+t*(-.28449672+t*(1.4214138+t*(-1.4531521+t*1.0614054))))*exp(-x*x);
    return distancePx<0.?1.-tail:tail;
}
#ifdef RUVIS_TEXTURE
// Mitchell-Netravali kernel (B=C=1/3), evaluated on premultiplied samples.
vec4 weights(float t) {
    vec4 u=vec4(1.-t,1.-t,t,t);
    vec4 nearWeight=(1.+u*(9.+u*(27.-21.*u)))/18.;
    vec4 farWeight=u*u*(7.*u-6.)/18.;
    return vec4(farWeight.x,nearWeight.y,nearWeight.z,farWeight.w);
}
vec4 sampleFrame(vec2 uv) {
    ivec2 size=textureSize(source,0);
    if(all(equal(vec2(size),axis.zw)) && all(equal(floor(axis.xy),axis.xy))){
        vec4 c=texture(source,uv);
        return vec4(floor(c.rgb*c.a*255.+.5)/255.,c.a);
    }
    vec2 p=uv*vec2(size)-.5;
    ivec2 start=ivec2(floor(p))-1;
    vec4 x=weights(fract(p.x)), y=weights(fract(p.y));
    vec4 sum=vec4(0.);
    for(int j=0;j<4;j++) for(int i=0;i<4;i++){
        ivec2 xy=clamp(start+ivec2(i,j),ivec2(0),size-1);
        vec4 v=texelFetch(source,xy,0);
        v.rgb=floor(v.rgb*v.a*255.+.5)/255.;
        sum+=v*(x[i]*y[j]);
    }
    sum=clamp(sum,0.,1.);
    if(mode.z>0.) sum.rgb=min(sum.rgb,vec3(sum.a));
    sum=floor(sum*255.+.5)/255.;
    return sum.a==0.?vec4(0.):sum;
}
#endif
// Path edges use little-endian floats in the existing byte atlas. Fetch
// without filtering so signed coordinates survive on GLES and WebGL2.
highp float componentAt(highp ivec2 pos) {
    highp uvec4 b=uvec4(texelFetch(source,pos,0)*255.+.5);
    return uintBitsToFloat(b.x | (b.y<<8u) | (b.z<<16u) | (b.w<<24u));
}
float pathCoverage() {
    vec3 center=vec3(floor(pixel)+.5,1.);
    vec2 local=vec2(dot(c1.xyz,center),dot(axis.xyz,center));
    if(any(lessThan(local,vec2(0)))||any(greaterThanEqual(local,box.zw-box.xy))) return 0.;
    mat2 basis=mat2(radii.x,border.x,radii.y,border.y);
    vec2 p=basis*(local/mode.z)+vec2(radii.z,border.z);
    vec2 dx=basis*(vec2(c1.x,axis.x)/mode.z);
    vec2 dy=basis*(vec2(c1.y,axis.y)/mode.z);
    vec4 jitter=vec4(-.375,-.125,.125,.375);
    vec4 counts[4];
    for(int j=0;j<4;j++) counts[j]=vec4(0);
    float reach=.375*(abs(dx.y)+abs(dy.y));
    highp int width=int(data.z);
    for(highp int i=0;i<int(data.w);i++){
        highp ivec2 pos=ivec2(data.xy)+ivec2((i*4)%width,(i*4)/width);
        float a=componentAt(pos+ivec2(1,0));
        float b=componentAt(pos+ivec2(3,0));
        if(a==b) {
            if(p.y+reach<componentAt(pos)||p.y-reach>=a)
                i+=int(componentAt(pos+ivec2(2,0)));
            continue;
        }
        if(p.y+reach<min(a,b)||p.y-reach>=max(a,b)) continue;
        float x=componentAt(pos);
        float slope=(componentAt(pos+ivec2(2,0))-x)/(b-a);
        for(int j=0;j<4;j++){
            vec4 sy=p.y+dy.y*jitter[j]+dx.y*jitter;
            vec4 sx=p.x+dy.x*jitter[j]+dx.x*jitter;
            counts[j]+=(step(a,sy)-step(b,sy))*(1.-step(x+(sy-a)*slope,sx));
        }
    }
    float sum=0.;
    for(int j=0;j<4;j++){
        vec4 n=abs(counts[j]);
        sum+=dot(mode.w>0.?mod(n,2.):min(n,1.),vec4(.0625));
    }
    return sum;
}
// Shared device-space boundary and color evaluation. Addresses are vec4 indices in the byte atlas.
highp ivec2 addressOf(highp int i) {
    highp int w=int(data.z);
    return ivec2(data.xy)+ivec2(i%w,i/w);
}
vec4 recordAt(highp int i) {
    highp ivec2 p=addressOf(i*4);
    return vec4(componentAt(p),componentAt(p+ivec2(1,0)),componentAt(p+ivec2(2,0)),componentAt(p+ivec2(3,0)));
}
vec4 quantize8(vec4 v){return floor(clamp(v,0.,1.)*255.+.5)/255.;}
vec4 premul(vec4 v){return vec4(v.rgb*v.a,v.a);}
float cross2(vec2 a,vec2 b){return a.x*b.y-a.y*b.x;}
float area2(vec2 a,vec2 b,vec2 c){return cross2(b-a,c-a);}
bool scanBefore(vec2 a,vec2 b){return a.y<b.y||(a.y==b.y&&a.x<b.x);}
// Split each coefficient into two 12-bit significands so the partial
// products preserve subpixel offsets before the final addition.
float planeDot(vec2 gradient,vec2 delta){
    vec2 high=uintBitsToFloat(floatBitsToUint(gradient)&uvec2(0xfffff000u));
    vec2 low=gradient-high;
    return dot(high,delta)+dot(low,delta);
}
float stripTriangle(vec2 p,vec2 a,vec2 b,vec2 c,float alpha,int planes){
    vec3 h=vec3(alpha,alpha,1.-alpha);
    if(scanBefore(b,a)&&scanBefore(b,c)){
        vec2 q=a;a=b;b=c;c=q;h=h.yzx;
    }else if(scanBefore(c,a)){
        vec2 q=c;c=b;b=a;a=q;h=h.zxy;
    }
    vec2 u=b-a,v=c-a,w=p-a;
    float den=cross2(u,v);
    vec2 xy=vec2(cross2(w,v),cross2(u,w))*sign(den);
    if(den==0.||min(xy.x,xy.y)<0.||xy.x+xy.y>abs(den)) return -1.;
    vec4 gradients=recordAt(planes);
    vec2 sPlane=gradients.xy,tPlane=gradients.zw;
    float s=planeDot(sPlane,w);
    float t=planeDot(tPlane,w);
    return clamp(h.x+s*(h.y-h.x)+t*(h.z-h.x),0.,1.);
}
bool ownsEdge(vec2 p,vec2 u,vec2 v,vec2 w){
    vec2 e=v-u;
    return area2(u,v,p)!=0.||((e.y<0.||(e.y==0.&&e.x>0.))==(area2(u,v,w)>0.));
}
bool meshOwns(vec2 p,vec2 a,vec2 b){
    vec2 e=b-a;
    float s=cross2(e,p-a);
    return s>0. || (s==0. && (e.y<0. || (e.y==0. && e.x>0.)));
}
float stripCoverage(vec2 p){
    bool mesh=all(equal(recordAt(0),vec4(0.))) && all(equal(recordAt(1),vec4(0.)));
    bool fill=false;
    for(highp int i=0;i<int(data.w);i+=4){
        vec4 ab=recordAt(i),cd=recordAt(i+1);
        if(mesh){
            vec2 a=ab.xy,b=ab.zw,c=cd.xy;
            if(meshOwns(p,a,b)&&meshOwns(p,b,c)&&meshOwns(p,c,a)){
                vec4 g=recordAt(i+3);
                vec2 w=p-a;
                return clamp(cd.z+planeDot(g.xy,w)*(cd.w-cd.z)+planeDot(g.zw,w)*(recordAt(i+2).x-cd.z),0.,1.);
            }
            continue;
        }
        vec2 a=ab.xy,b=ab.zw,c=cd.xy,d=cd.zw;
        if((c.y>p.y)!=(d.y>p.y) && (area2(c,d,p)>0.)==(d.y>c.y)) fill=!fill;
        if(p.y<min(min(a.y,b.y),min(c.y,d.y))||p.y>max(max(a.y,b.y),max(c.y,d.y))) continue;
        // Each triangle owns its edges independently, even when the
        // other triangle collapses at a miter.
        float t=ownsEdge(p,b,c,a)&&ownsEdge(p,c,a,b)?stripTriangle(p,a,b,c,0.,i+2):-1.;
        if(t>=0.)return t;
        if(!ownsEdge(p,d,a,c)||!ownsEdge(p,a,c,d))continue;
        t=stripTriangle(p,c,d,a,1.,i+3);
        if(t>=0.)return t;
    }
    return float(fill);
}
float implicitCoverage(int i,vec2 p){
    vec4 b=recordAt(i+1);
    {
        vec2 q=p-b.yz;
        if(b.x==4.) {
            vec2 f=p-b.yz;
            for(int edge=0;edge<3;edge++){
                int j=i+2+5*edge;
                vec4 inner=recordAt(j),outer=recordAt(j+1),endpoints=recordAt(j+2);
                vec4 corner=recordAt(j+3),normals=recordAt(j+4);
                vec2 a=p-inner.xy,z=p-endpoints.xy,c=p-outer.xy,e=p-endpoints.zw;
                vec2 prev=p-corner.xy,mid=p-corner.zw;
                if(cross2(a,prev)>=0. && cross2(c,a)>=0.)
                    return clamp(.5+dot(a,cross2(mid,a)>=0.?normals.xy:normals.zw),0.,1.);
                float dist=dot(a,inner.zw);
                if(dist>=0.){
                    if(cross2(z,f)>=0. && cross2(f,a)>=0.)return min(1.,.5+dist);
                }else if(cross2(c,z)>=0.){
                    if(cross2(a,c)>=0.)return max(0.,.5+dist);
                }else if(cross2(e,z)>=0. && cross2(c,e)>=0.)
                    return clamp(.5+dot(z,outer.zw),0.,1.);
            }
            return 0.;
        }
        vec4 basis=recordAt(i+2);
        float d;
        if(b.x==1.){
            vec2 center=roundEven(b.yz*256.)/256.;
            q=p-center;
            for(int j=0;j<8;j++){
                vec4 s=recordAt(i+3+j),t=recordAt(i+3+(j+1)%8);
                vec2 a=s.xy-center,c=t.xy-center;
                vec2 weights=vec2(cross2(q,c),cross2(a,q));
                if(all(greaterThanEqual(weights,vec2(0.)))){
                    vec4 o=vec4(center,0.,0.);
                    if(scanBefore(t.xy,s.xy)&&scanBefore(t.xy,o.xy)){
                        vec4 tmp=s;s=t;t=o;o=tmp;
                    }else if(scanBefore(o.xy,s.xy)){
                        vec4 tmp=o;o=t;t=s;s=tmp;
                    }
                    vec4 g=recordAt(i+11+j);
                    vec2 w=p-s.xy;
                    vec2 uv=s.zw+planeDot(g.xy,w)*(t.zw-s.zw)+planeDot(g.zw,w)*(o.zw-s.zw);
                    return clamp((basis.x+.5)*(1.-length(uv)),0.,1.);
                }
            }
            return 0.;
        }else if(b.x==2.){
            vec2 lo=min(basis.xy,vec2(0.))+min(basis.zw,vec2(0.));
            vec2 hi=max(basis.xy,vec2(0.))+max(basis.zw,vec2(0.));
            vec2 dist=clamp(q-lo+.5,0.,1.)+clamp(hi-q+.5,0.,1.)-1.;
            float winding=sign(cross2(basis.xy,basis.zw)),f=b.w>0.?dist.x*dist.y:1.;
            for(int j=0;j<4;j++){
                vec4 s=recordAt(i+3+j),t=recordAt(i+3+(j+1)%4);
                vec2 a=s.xy,h=t.xy,c=t.zw,l=s.zw;
                float outer=area2(a,h,p);
                if(winding*outer<=0.)return 0.;
                if(winding*area2(l,c,p)>=0.)continue;
                bool first=j==1?winding*area2(a,c,p)<=0.:winding*area2(h,l,p)>=0.;
                float value=first?outer/area2(a,h,j==1?c:l):1.-area2(c,l,p)/area2(c,l,j==1?a:h);
                f=min(f,value);
            }
            return clamp(f,0.,1.);
        }else{
            for(int j=0;j<3;j++){
                vec4 a=recordAt(i+5+j);
                vec4 h=recordAt(i+(j==0?3:5))-a;
                vec4 l=recordAt(i+(j==2?6:4))-a;
                float det=cross2(h.xy,l.xy);
                if(det==0.)continue;
                vec2 delta=p-a.xy;
                vec2 w=vec2(cross2(delta,l.xy),cross2(h.xy,delta))/det;
                if(min(w.x,w.y)<0.||w.x+w.y>1.)continue;
                vec2 uv=a.zw+w.x*h.zw+w.y*l.zw;
                vec2 gradient=2.*uv.x*vec2(h.z,l.z)-vec2(h.w,l.w);
                float magnitude=length(gradient.x*l.xy-gradient.y*h.xy)/abs(det);
                return clamp(.5+(uv.y-uv.x*uv.x)/magnitude,0.,1.);
            }
            float u=dot(q,basis.xy),v=dot(q,basis.zw);
            if(u<0.||u>1.||u>=v)return 0.;
            d=(u-v)/length(basis.xy-basis.zw);
        }
        return clamp(.5+d,0.,1.);
    }
}
#ifdef RUVIS_EFFECTS
// Keep the four independent UNORM channels in registers as one vector.
vec4 meshPixel(vec4 v,bool guard){
    v=clamp(v,0.,1.);
    uvec4 bits=floatBitsToUint(v);
    if(guard)bits+=3u+((bits>>3u)&1u);
    vec4 product=mix(uintBitsToFloat(bits&~511u),floor(v*262144.)/262144.,lessThan(v,vec4(.0625)));
    return roundEven(product*255.)/255.;
}
#else
float meshChannel(float v,bool guard){
    v=clamp(v,0.,1.);
    uint b=floatBitsToUint(v);
    float product=v<.0625?floor(v*262144.)/262144.:
        uintBitsToFloat((guard?b+3u+((b>>3u)&1u):b)&~511u);
    return roundEven(product*255.)/255.;
}
vec4 meshPixel(vec4 v,bool guard){
    return vec4(meshChannel(v.r,guard),meshChannel(v.g,guard),meshChannel(v.b,guard),meshChannel(v.a,guard));
}
vec4 meshPixel(vec4 v){return meshPixel(v,true);}
#endif
int orderedBits(int n){return ((n&1)<<4)|((n&2)<<1)|((n&4)>>2);}
#if defined(RUVIS_DETAIL) || defined(RUVIS_EFFECTS)
// Effect snapshots use client coordinates even on bottom-up EGL surfaces.
vec4 effectSample(ivec2 p,bool extendEdge) {
    ivec2 size=ivec2(data.zw);
    ivec2 q=clamp(p,ivec2(0),size-1);
    bool valid=extendEdge || all(equal(p,q));
    if(viewport.y>0.)q.y=size.y-1-q.y;
    return texelFetch(source,q,0)*float(valid);
}
#endif
#ifdef RUVIS_CANVAS
float coverageAt(int i,vec2 p){
    vec4 b=recordAt(i+1);
    if(any(lessThan(p,b.xy-.5))||any(greaterThan(p,b.zw+.5)))return 0.;
    vec4 head=recordAt(i);
    if(head.w>0.){
        vec2 span=min(min(p+.5-b.xy,b.zw-p+.5),b.zw-b.xy);
        float cov=clamp(min(span.x,span.y),0.,1.);
        if(head.w<2.||cov<=0.||cov>=1.||any(lessThanEqual(b.zw-b.xy,vec2(1.))))return cov;
        vec4 o=b+vec4(-.5,-.5,.5,.5),h=b-vec4(-.5,-.5,.5,.5);
        vec2 a,d,c,e;int base=i+2;
        if(cov==b.z-p.x+.5){base+=4;a=o.zy;d=o.zw;c=h.zw;e=h.zy;}
        else if(cov==p.y+.5-b.y){base+=2;a=o.zy;d=o.xy;c=h.xy;e=h.zy;}
        else if(cov==b.w-p.y+.5){base+=6;a=o.xw;d=o.zw;c=h.zw;e=h.xw;}
        else{a=o.xy;d=o.xw;c=h.xw;e=h.xy;}
        bool second=area2(a,c,p)==0. && ((c.y>a.y)==(area2(a,d,c)<0.));
        float s=second?-1.:stripTriangle(p,a,d,c,0.,base);
        return s>=0.?s:max(0.,stripTriangle(p,c,e,a,1.,base+1));
    }
    vec4 jitter=vec4(-.375,-.125,.125,.375);
    vec4 counts[4];
    for(int j=0;j<4;j++) counts[j]=vec4(0.);
    for(highp int k=0;k<int(head.x);k++){
        vec4 edge=recordAt(i+2+k);
        if(p.y+.375<min(edge.y,edge.w)||p.y-.375>=max(edge.y,edge.w))continue;
        vec4 ys=p.y+jitter;
        vec4 cut=edge.x+(ys-edge.y)*((edge.z-edge.x)/(edge.w-edge.y));
        vec4 dir=step(edge.y,ys)-step(edge.w,ys);
        for(int j=0;j<4;j++)counts[j]+=dir*(1.-step(cut,vec4(p.x+jitter[j])));
    }
    float sum=0.;
    for(int j=0;j<4;j++){
        vec4 n=abs(counts[j]);
        sum+=dot(head.y>0.?mod(n,2.):min(n,1.),vec4(.0625));
    }
    return sum;
}
vec4 bitmapAt(vec4 b,float tiling,vec2 p){
    if(tiling==0.)p=clamp(p,vec2(0.),b.yz-1.);
    if(tiling==1.||tiling==2.)p.x=mod(p.x,b.y);
    if(tiling==1.||tiling==3.)p.y=mod(p.y,b.z);
    if(any(lessThan(p,vec2(0.)))||any(greaterThanEqual(p,b.yz)))return vec4(0.);
    return texelFetch(source,addressOf(int(b.x)*4+int(p.x)+int(p.y)*int(b.y)),0);
}
vec4 gradientPixel(vec4 v,vec2 p,float coverage){
    ivec2 cell=ivec2(floor(p));
    int order=orderedBits(cell.x)|(orderedBits(cell.y)<<1);
    float threshold=floor((float(order)+.5)*255./64.+.5)/255.;
    if(coverage<1.)return meshPixel(premul(vec4(clamp(v.rgb+(threshold-.5)/255.,0.,1.),v.a))*coverage,false);
    return premul(vec4(meshPixel(v+vec4((threshold-.5)/255.)).rgb,quantize8(v).a));
}
vec4 brushAt(highp int i,float kind,vec2 p,float coverage){
    vec4 b=recordAt(i+3);
    if(kind==0.)return premul(b);
    vec4 x=recordAt(i+1),y=recordAt(i+2);
    vec2 uv=vec2(dot(x.xyz,vec3(p,1.)),dot(y.xyz,vec3(p,1.)));
    if(kind==4.){
        if(x.w==0.)return bitmapAt(b,y.w,floor(uv));
        vec2 cell=floor(uv-.5),f=fract(uv-.5);
        return mix(quantize8(mix(bitmapAt(b,y.w,cell),bitmapAt(b,y.w,cell+vec2(1,0)),f.x)),
                   quantize8(mix(bitmapAt(b,y.w,cell+vec2(0,1)),bitmapAt(b,y.w,cell+1.),f.x)),f.y);
    }
    vec2 d=b.zw-b.xy,v=uv-b.xy;
    float t;
    if(kind==1.){
        if(dot(d,d)==0.)return vec4(0.);
        // Same stop selection as Skia's linear gradient layout.
        t=dot(v,d)/dot(d,d);
        if(recordAt(i+5).z>0.)t+=1e-5;
    }else if(kind==2.){
        vec2 radius=recordAt(i+4).xy;
        float r=radius.x,dr=radius.y-r;
        float a=dot(d,d)-dr*dr,h=dot(v,d)+r*dr,c=dot(v,v)-r*r;
        if(a==0.){
            if(h==0.)return vec4(0.);
            t=c/(2.*h);
        }else{
            float disc=h*h-a*c;
            if(disc<0.)return vec4(0.);
            float delta=sign(a)*sqrt(disc);
            t=(h+delta)/a;
            if(r+dr*t<0.)t=(h-delta)/a;
        }
        if(r+dr*t<0.)return vec4(0.);
    }else{
        float angle=all(equal(v,vec2(0.)))?0.:atan(v.y,v.x);
        t=fract((angle-b.z)/6.28318530718);
    }
    vec4 stops=recordAt(i+5);
    vec4 prev=vec4(0.);float last=0.;
    for(highp int k=0;k<int(stops.y);k++){
        highp int addr=int(stops.x)+2*k;
        float at=recordAt(addr).x;
        vec4 col=recordAt(addr+1);
        if(t<at){
            vec4 v=k==0?col:mix(prev,col,(t-last)/(at-last));
            return stops.z>0.?gradientPixel(v,p,coverage):premul(quantize8(v));
        }
        prev=col;last=at;
    }
    return coverage<1.?gradientPixel(prev,p,coverage):premul(prev);
}
vec4 sourceAt(highp int i,vec4 head,vec4 path,vec4 fx,vec2 p){
    float coverage=coverageAt(int(path.x),p);
    if(coverage==0.)return vec4(0.);

    bool gradientEdge=head.y>=1.&&head.y<=3.&&coverage<1.&&recordAt(i+5).z>0.&&recordAt(int(path.x)).w>0.;
    vec4 ink=brushAt(i,head.y,p,gradientEdge?coverage:1.);
    if(gradientEdge)coverage=1.;
    if(head.y==0. && path.w==0. && fx.y==0. && recordAt(int(path.x)).w>0.)
        return meshPixel(recordAt(i+4)*coverage,false);
    vec4 s=quantize8(quantize8(quantize8(ink)*coverage)*head.z);
    for(highp int k=0;k<int(path.w)&&s.a>0.;k++){
        highp int a=int(fx.x)+k*5;
        vec4 v=vec4(s.rgb/s.a,s.a);
        if((int(fx.w)&(1<<k))!=0){
            vec4 bytes=floor(v*255.+.5);
            vec4 channels=floor(clamp(bytes*recordAt(a)+255.*recordAt(a+1),0.,255.));
            s=quantize8(premul(channels/255.));
            continue;
        }
        vec4 u=vec4(dot(recordAt(a),v),dot(recordAt(a+1),v),dot(recordAt(a+2),v),dot(recordAt(a+3),v))+recordAt(a+4);
        s=quantize8(premul(clamp(u,0.,1.)));
    }
    return s;
}
// Three box passes, expressed as a compact separable kernel.
float triCount(float x){return x<0.?0.:(x+1.)*(x+2.)*.5;}
float weight(float x,float r){
    float n=r*2.+1.,k=3.*r-abs(x);
    return (triCount(k)-3.*triCount(k-n))/(n*n*n);
}
float integralAt(vec4 table,float d,float sigma){
    float p=clamp((.5+d/(6.*sigma))*(-table.w)-.5,0.,-table.w-1.);
    int i=int(p);
    float phase=roundEven(fract(p)*256.)/256.;
    return mix(recordAt(int(table.z)+i).x,recordAt(int(table.z)+min(i+1,int(-table.w)-1)).x,phase);
}
vec4 filteredAt(highp int i,vec4 head,vec4 path,vec4 fx,vec2 p){
    float radius=max(fx.y,fx.z);
    vec2 q=fx.z>=0.?p-recordAt(i+8).xy:p;
    vec4 b=recordAt(int(path.x)+1);
    vec4 result=vec4(0.),original=vec4(0.);
    bool shadow=fx.z>=0.;
    vec4 kernel=recordAt(i+8);
    bool analytic=kernel.w<0.;
    if(analytic){
        float x=integralAt(kernel,q.x-b.x,radius)+integralAt(kernel,b.z-q.x,radius)-1.;
        float y=integralAt(kernel,q.y-b.y,radius)+integralAt(kernel,b.w-q.y,radius)-1.;
        vec4 layer=meshPixel(premul(recordAt(i+9))*(max(x,0.)*max(y,0.)),false);
        vec4 fg=meshPixel(recordAt(i+4)*coverageAt(int(path.x),p),false);
        return quantize8(fg+layer*(1.-fg.a));
    }
    bool gaussian=kernel.w>0.;
    int support=gaussian?int(kernel.w):int(radius)*3,side=2*support+1;
    bool nearSource=all(greaterThanEqual(q,b.xy-3.*radius-.5))&&all(lessThanEqual(q,b.zw+3.*radius+.5));
    int taps=nearSource?side*side:0;
    vec4 row=vec4(0.);
    // Share one source evaluator between the kernel and the foreground.
    for(int k=0;k<taps+(shadow?1:0);k++){
        vec2 delta=vec2(k%side-support,k/side-support);
        vec4 ink=sourceAt(i,head,path,fx,k==taps?p:q+delta);
        if(k==taps)original=ink;
        else if(gaussian){
            // Small kernels fit in the single-pass 2D convolution budget.
            if(side*side<=28){
                result+=ink*(recordAt(int(kernel.z)+k%side).x*recordAt(int(kernel.z)+k/side).x);
                continue;
            }
            row+=ink*recordAt(int(kernel.z)+k%side).x;
            if(k%side==side-1){
                result+=meshPixel(row)*recordAt(int(kernel.z)+k/side).x;
                row=vec4(0.);
            }
        }
        else result+=ink*(weight(delta.y,radius)*weight(delta.x,radius));
    }
    if(gaussian)result=meshPixel(result,side*side>28);
    if(shadow)result=original+premul(recordAt(i+9))*result.a*(1.-original.a);
    return quantize8(result);
}
float lum(vec3 v){return dot(v,vec3(.30,.59,.11));}
float sat(vec3 v){return max(v.x,max(v.y,v.z))-min(v.x,min(v.y,v.z));}
vec3 setSat(vec3 v,float s){float a=sat(v);return a>0.?(v-min(v.x,min(v.y,v.z)))*s/a:vec3(0.);}
vec3 setLum(vec3 v,float l){
    v+=l-lum(v);
    float lo=min(v.x,min(v.y,v.z)),hi=max(v.x,max(v.y,v.z));
    if(lo<0.)v=l+(v-l)*l/(l-lo);
    if(hi>1.)v=l+(v-l)*(1.-l)/(hi-l);
    return v;
}
float channel(float op,float s,float d){
    if(op==11.)return s*d;
    if(op==12.)return s+d-s*d;
    if(op==13.)return d<=.5?2.*s*d:1.-2.*(1.-s)*(1.-d);
    if(op==14.)return min(s,d);
    if(op==15.)return max(s,d);
    if(op==16.)return d==0.?0.:s==1.?1.:min(1.,d/(1.-s));
    if(op==17.)return d==1.?1.:s==0.?0.:1.-min(1.,(1.-d)/s);
    if(op==18.)return s<=.5?2.*s*d:1.-2.*(1.-s)*(1.-d);
    if(op==19.)return s<=.5?d-(1.-2.*s)*d*(1.-d):d+(2.*s-1.)*((d<=.25?((16.*d-12.)*d+4.)*d:sqrt(d))-d);
    if(op==20.)return abs(d-s);
    return s+d-2.*s*d;
}
vec4 composeAt(float op,vec4 s,vec4 d){
    float a=s.a,b=d.a;
    if(op==0.)return s+d*(1.-a);
    if(op==1.)return s*b;
    if(op==2.)return s*(1.-b);
    if(op==3.)return s*b+d*(1.-a);
    if(op==4.)return d+s*(1.-b);
    if(op==5.)return d*a;
    if(op==6.)return d*(1.-a);
    if(op==7.)return d*a+s*(1.-b);
    if(op==8.)return min(s+d,1.);
    if(op==9.)return s;
    if(op==10.)return s*(1.-b)+d*(1.-a);
    if(op==26.)return vec4(0.);
    if(op==27.)return d;
    if(op==28.)return s*d;
    vec3 x=a>0.?s.rgb/a:vec3(0.),y=b>0.?d.rgb/b:vec3(0.);
    vec3 c;
    if(op==22.)c=setLum(setSat(x,sat(y)),lum(y));
    else if(op==23.)c=setLum(setSat(y,sat(x)),lum(y));
    else if(op==24.)c=setLum(x,lum(y));
    else if(op==25.)c=setLum(y,lum(x));
    else c=vec3(channel(op,x.r,y.r),channel(op,x.g,y.g),channel(op,x.b,y.b));
    return vec4(c,1.)*a*b+s*(1.-b)+d*(1.-a);
}
// Integrate the same weighted subscanline intervals as coverage::Strike.
float strikeCoverage(highp int base, vec2 q, highp int rows, bool stroke){
    vec2 row=recordAt(rows+int(q.y)).xy;
    if(stroke){
        vec2 edges=row;
        highp int delta[13];
        for(highp int j=0;j<13;j++)delta[j]=0;
        for(highp int k=0;k<int(edges.y);k++){
            highp ivec3 edge=ivec3(recordAt(int(edges.x)+k).xyz);
            highp int start=4*int(q.x)-4;
            highp int l=max(0,edge.x-start),r=min(12,edge.y-start);
            if(l<r){
                delta[l]+=edge.z;
                delta[r]-=edge.z;
            }
        }
        highp int area=0;
        highp ivec3 rgb=ivec3(0);
        for(highp int k=0;k<12;k++){
            area+=delta[k];
            rgb+=ivec3(recordAt(base+65+k).xyz)*min(area,255);
        }
        rgb=min(rgb/256,255);
        highp int gray=(rgb.x+rgb.y+rgb.z)/3;
        return recordAt(base+1+gray/4)[gray%4];
    }

    highp ivec3 starts=ivec3(int(q.x)*6)+ivec3(-2,0,2);
    highp ivec3 sums=ivec3(0);
    for(highp int k=0;k<int(row.y);k++){
        highp ivec3 span=ivec3(recordAt(int(row.x)+k).xyz);
        sums+=max(min(starts+6,span.y)-max(starts,span.x),0)*span.z;
    }
    sums=(sums*255+108)/216;
    highp int a=(sums.x+sums.y+sums.z)/3;
    return recordAt(base+1+a/4)[a%4];
}
vec4 canvasAt(vec2 p){
    vec4 dst=vec4(0.);
    highp int i=0;
    for(highp int n=0;n<int(data.w);n++){
        vec4 head=recordAt(i),path=recordAt(i+6),fx=recordAt(i+7);
        float mask=1.;
        highp int j=int(path.y);
        for(highp int k=0;k<int(path.z);k++){
            mask*=coverageAt(j,p);
            j+=int(recordAt(j).x)+2;
        }
        if(mask>0.){
            vec4 s;
            if(recordAt(int(path.x)).z<0.){
                highp int base=int(path.x);
                vec4 run=recordAt(base);
                bool stroke=run.w<0.;
                highp int boxes=base+(stroke?77:65);
                vec4 ink=premul(recordAt(i+3));
                for(highp int g=0;g<int(run.x);g++){
                    highp int idx=boxes+2*g;
                    vec4 box=recordAt(idx);
                    vec2 q=floor(p)-box.xy;
                    if(q.x<0.||q.y<0.||q.x>=box.z||q.y>=box.w)continue;
                    float a=strikeCoverage(base,q,int(recordAt(idx+1).x),stroke);
                    dst=quantize8(ink*a+dst*(1.-a));
                }
                i=int(head.x);
                continue;
            }else if(recordAt(int(path.x)).z>0.){
                s=meshPixel(quantize8(premul(recordAt(i+3)))*implicitCoverage(int(path.x),p));
            }else if(head.w==11. && head.y==0. && path.w==0. && fx.y==0. && fx.z<0. && recordAt(int(path.x)).w>0. && mask==1.){
                float cov=coverageAt(int(path.x),p);
                vec4 ink=recordAt(i+4);
                dst=meshPixel(mix(dst,composeAt(head.w,ink,dst),cov),false);
                i=int(head.x);
                continue;
            }else s=filteredAt(i,head,path,fx,p);
            dst=quantize8(mix(dst,composeAt(head.w,s,dst),mask));
        }
        i=int(head.x);
    }
    return dst;
}
void main(){
    {
        // Interpolated varyings can drift a few ULPs across tile boundaries.
        // Evaluate transforms at the framebuffer sample center.
        vec3 center=vec3(floor(pixel)+.5,1.);
        vec2 p=vec2(dot(c1.xyz,center),dot(axis.xyz,center));
        if(axis.w==0. && (any(lessThan(p,vec2(0.)))||any(greaterThanEqual(p,box.zw-box.xy))))discard;
        color=canvasAt(p)*mode.y;
        return;
    }
}
#elif defined(RUVIS_PATHS)
void main(){
        if(c1.w>0.){
            vec3 pos=vec3(floor(pixel)+.5,1.);
            vec2 p=vec2(dot(c1.xyz,pos),dot(axis.xyz,pos));
            if(axis.w==0. && (any(lessThan(p,vec2(0.)))||any(greaterThanEqual(p,box.zw-box.xy))))discard;
            float coverage=c1.w==2.?stripCoverage(p+vec2(radii.z,border.z)):implicitCoverage(-1,p);
            color=meshPixel(c0*coverage,false)*mode.y;
        }else color=c0*(mode.y*pathCoverage());
}
#elif defined(RUVIS_DETAIL)
// Closest point along the clockwise rounded centreline. Track arc length
// across corner quadrants so the dash phase never restarts at an edge.
float patternedStroke(vec2 p){
    float h=mode.z*.5;
    vec4 r=max(radii-h,vec4(0.));
    vec4 b=box+vec4(h,h,-h,-h);
    vec2 corners[4]=vec2[4](b.xy,b.zy,b.zw,b.xw);
    vec2 dirs[4]=vec2[4](vec2(1,0),vec2(0,1),vec2(-1,0),vec2(0,-1));
    float len=0.,best=1e30,along=0.;
    for(int i=0;i<4;i++){
        int j=(i+1)%4;
        vec2 d=dirs[i],n=dirs[j];
        vec2 a=corners[i]+d*r[i],end=corners[j]-d*r[j];
        float w=max(0.,dot(end-a,d));
        float x=clamp(dot(p-a,d),0.,w);
        float dist=length(p-a-d*x);
        if(dist<best){best=dist;along=len+x;}
        len+=w;
        vec2 v=p-end-n*r[j];
        float vx=dot(v,d),vy=-dot(v,n);
        if(r[j]>0. && vx>0. && vy>0.){
            dist=abs(length(v)-r[j]);
            if(dist<best){best=dist;along=len+r[j]*atan(vx,vy);}
        }
        len+=1.57079632679*r[j];
    }
    float gap;
    if(mode.w>0.){
        float period=4.*h;
        float phase=mod(along,period);
        float nearest=min(phase, min(period-phase,len-along));
        gap=length(vec2(nearest,best))-h;
    }else{
        float x=abs(mod(along,12.*h)-3.*h)-3.*h;
        vec2 delta=vec2(x,best-h);
        gap=length(max(delta,vec2(0.)))+min(max(delta.x,delta.y),0.);
    }
    return clamp(.5-gap,0.,1.);
}
void main(){
    vec2 center=floor(pixel)+.5;
    if(mode.x==24.){
        color=border*patternedStroke(center);
        return;
    }
    ivec2 at=ivec2(floor(center-data.xy))-ivec2(floor(c1.xy));
    vec2 t=fract(c1.xy);
    float coverage=mix(mix(effectSample(at,false).a,effectSample(at-ivec2(1,0),false).a,t.x),
                 mix(effectSample(at-ivec2(0,1),false).a,effectSample(at-1,false).a,t.x),t.y);
    // Quantize the mask alpha before tinting, as in the software shadow.
    float a=floor(coverage*c0.a*255.+.5);
    color=vec4(floor(c0.rgb/max(c0.a,1./255.)*a+.5),a)/255.;
}
#elif defined(RUVIS_EFFECTS)
// Range reduction confines the alternating atan series to |z| <= tan(pi/8).
// Native two-argument atan precision varies between GLES implementations.
float conicAngle(vec2 v){
    vec2 a=abs(v);
    if(max(a.x,a.y)==0.)return 0.;
    float z=min(a.x,a.y)/max(a.x,a.y);
    bool octant=z>0.414213562373095;
    if(octant)z=(z-1.)/(z+1.);
    float k=z*z;
    float sum=1./21.;
    // Fixed Horner coefficients avoid an integer loop and runtime division.
    sum=1./19.-k*sum;
    sum=1./17.-k*sum;
    sum=1./15.-k*sum;
    sum=1./13.-k*sum;
    sum=1./11.-k*sum;
    sum=1./9.-k*sum;
    sum=1./7.-k*sum;
    sum=1./5.-k*sum;
    sum=1./3.-k*sum;
    sum=1.-k*sum;
    float angle=z*sum+(octant?.7853981633974483:0.);
    if(a.y>a.x)angle=1.5707963267948966-angle;
    if(v.x<0.)angle=3.141592653589793-angle;
    return v.y<0.?-angle:angle;
}
vec4 effectPixel(){
    vec2 center=floor(pixel)+.5;
    ivec2 p=ivec2(floor(center-data.xy));
    // Share the four fetches without changing the order of the reductions.
    vec4 result=vec4(0.);
    if(mode.x==21. || mode.x==22.) {
        vec2 v=(vec2(p)+.5)*.5-.5;
        ivec2 a=mode.x==21.?p*2:ivec2(floor(v));
        vec2 f=fract(v);
        bool e=mode.w>0.;
        vec4 tl=effectSample(a,e),tr=effectSample(a+ivec2(1,0),e);
        vec4 bl=effectSample(a+ivec2(0,1),e),br=effectSample(a+ivec2(1),e);
        result=mode.x==21. ? .25*(tl+tr+bl+br):mix(mix(tl,tr,f.x),mix(bl,br,f.x),f.y);
    }
    else if(mode.x==11.){
        int radius=int(mode.z);
        bool clampEdge=mode.w>0.;
        ivec2 stepDir=ivec2(box.xy);
        vec4 sum=vec4(0.);
        vec4 weights[5]=vec4[5](c0,c1,axis,radii,border);
        // Map to texture coordinates once. Clip transparent taps to the
        // active rectangle, not the (possibly larger) scratch allocation.
        bool square=box.z==-2.;
        ivec2 hi=ivec2(data.zw)-1;
        int dy=viewport.y>0.?-1:1;
        ivec2 base=ivec2(p.x,dy<0?hi.y-p.y:p.y);
        // Keep the row cursor out of the long separable loop. Small square
        // kernels still use a single row-major walk with the same sum order.
        if(square){
            int x=-radius,y=-radius;
            int side=2*radius+1;
            for(int j=0;j<side*side;j++){
                ivec2 q=base+ivec2(x,y*dy);
                float weight=c0[abs(x)]*c0[abs(y)];
                if(++x>radius){x=-radius;y++;}
                ivec2 tap=clamp(q,ivec2(0),hi);
                if(!clampEdge && any(notEqual(q,tap)))continue;
                sum+=floor(texelFetch(source,tap,0)*255.+.5)*weight;
            }
        }else{
            int at=stepDir.x!=0?p.x:p.y;
            int last=stepDir.x!=0?hi.x:hi.y;
            int lo=clampEdge?-radius:max(-radius,-at);
            int endTap=clampEdge?radius:min(radius,last-at);
            stepDir.y*=dy;
            ivec2 q=base+lo*stepDir;
            for(int i=lo;i<=endTap;i++){
                int k=abs(i);
                float weight;
                if(box.z<0.)weight=box.w;
                else if(radius<20)weight=weights[k/4][k%4];
                else weight=exp(-.5*pow(float(k)/box.z,2.))*box.w;
                vec4 sampleValue=texelFetch(source,clamp(q,ivec2(0),hi),0);
                sum+=floor(sampleValue*255.+.5)*weight;
                q+=stepDir;
            }
        }
        result=!square && box.z<0.?floor(sum+.5)/255.:meshPixel(sum/255.,!square);
    }
    else if((mode.x==14. && mode.z!=4.) || mode.x==15.){
        vec2 uv=(center-box.xy)/(box.zw-box.xy);
        if(mode.x==14. && (any(lessThan(uv,vec2(0.)))||any(greaterThanEqual(uv,vec2(1.)))))return vec4(0.);
        vec2 v=uv-axis.xy;
        float t=0.;
        if(mode.z==5.)t=dot(center-box.xy-axis.xy*data.xy,sign(axis.zw));
        if(mode.z==1.)t=dot(v,axis.zw)/dot(axis.zw,axis.zw);
        if(mode.z==2.)t=length(v/axis.zw);
        if(mode.z==3.){
            v*=data.xy;
            t=fract(conicAngle(v)/6.28318530718-axis.z);
        }
        // Match the CPU's nearest cycle origin for short hard-stop intervals.
        float origin=0.,base=0.;
        if(mode.w>0.){
            float period=radii.w-radii.z;
            origin=radii.z+round((t-radii.z)/period)*period;
            base=t<origin?radii.w:radii.z;
        }
        vec2 domain=origin+(border.xy-base);
        if(t<domain.x || t>=domain.y)discard;
        vec2 span=origin+(radii.xy-base);
        float f=span.x==span.y?step(span.x,t):clamp((t-span.x)/(span.y-span.x),0.,1.);
        vec4 c=mix(c0,c1,f);
        if(mode.x==14.)return vec4(c.a);
        ivec2 cell=ivec2(center);
        int order=orderedBits(cell.x)|(orderedBits(cell.y)<<1);
        float threshold=floor((float(order)+.5)*255./64.+.5)/255.;
        float a=floor(c.a*255.+.5);
        result=vec4(min(floor(c.rgb*255.+threshold),vec3(a)),a)/255.;
    }
    else if(mode.x==14. || mode.x==16. || mode.x==17.) {
        // Share the corner evaluation across inset and group masks.
        float outer=clamp(.5-distanceToEdges(center,box,radii),0.,1.);
        if(mode.x==14.){
            if(mode.w>0.)outer*=mix(c1.x,c1.y,clamp((length(center-c0.xy)-c0.z)/(c0.w-c0.z),0.,1.));
            return vec4(outer);
        }
        if(mode.x==16.)return any(greaterThanEqual(box.xy,box.zw))?vec4(0.):vec4(outer);
        result=c0*outer*(1.-effectSample(p,false).a);
    }
    else {
        // Single-tap operations differ in blend state, not texture addressing.
        if(mode.x==19. && all(greaterThanEqual(center,box.xy)) && all(lessThan(center,box.zw)))discard;
        if(mode.x==12.)p-=ivec2(roundEven(c1.xy));
        vec4 src=effectSample(p,false);
        if(mode.x==12.)return c0*src.a;
        if(mode.x!=13.)return mode.x==20.?src:src*mode.y;
        if(src.a==0. && mode.z==0.)return vec4(0.);
        vec4 s=vec4(src.rgb/max(src.a,1./255.),src.a);
        vec4 outColor;
        if(mode.z>0.){
            // Match the byte-domain component LUT before truncation.
            vec4 bytes=floor(s*255.+.5);
            outColor=clamp(floor(bytes*vec4(c0.x,c1.y,axis.z,radii.w)+255.*border),0.,255.)/255.;
        }else{
            outColor=clamp(vec4(dot(s,c0),dot(s,c1),dot(s,axis),dot(s,radii))+border,0.,1.);
        }
        float alpha=floor(outColor.a*255.+.5);
        result=vec4(floor(outColor.rgb*alpha+.5),alpha)/255.;
    }
    return result;
}
void main(){color=effectPixel();}
#else
void main(){
    if(mode.x==9.) {
        vec2 samplePos=floor(pixel)+.5;
        float cov=1.;
        if(mode.z>0.) {
            // Same snapped vertices and strip diagonal as the software rasterizer.
            vec4 ring[4]=vec4[4](c1,axis,radii,border);
            for(int k=0;k<4;k++) {
                int i=k==1?2:k;
                int j=k==1?1:(k+1)%4;
                vec2 a=ring[i].xy,b=ring[j].xy,c=ring[i].zw,d=ring[j].zw;
                float w=area2(a,b,c),h=area2(c,d,b);
                if(w!=0. && h!=0.) cov=min(cov,area2(c,b,samplePos)*w<0.?
                    area2(a,b,samplePos)/w:1.-area2(c,d,samplePos)/h);
            }
        } else {
            vec3 p=vec3(samplePos,1.);
            vec2 local=vec2(dot(c1.xyz,p),dot(axis.xyz,p));
            if(data.x>0.) {
                vec2 gaps=min(local-box.xy,box.zw-local)/data.xy;
                cov=.5+min(gaps.x,gaps.y);
            } else {
                if(any(lessThan(local,box.xy))||any(greaterThanEqual(local,box.zw))) discard;
                if(any(greaterThan(radii,vec4(0.))))cov=.5-distanceToBox(local);
            }
        }
        color=c0*(mode.y*clamp(cov,0.,1.));
        return;
    }
    float opacity=mode.y;
#ifdef RUVIS_TEXTURE
    if(mode.x==5.) {
        vec3 p=vec3(pixel,1.);
        vec2 pos=vec2(dot(c0.xyz,p),dot(c1.xyz,p));
        vec2 local=pos-border.xy;
        vec2 uv=(local-axis.xy)/axis.zw;
        if(any(lessThan(pos,border.xy))||any(greaterThanEqual(pos,border.xy+border.zw))
            ||any(lessThan(local,floor(axis.xy+.5)))||any(greaterThanEqual(local,floor(axis.xy+axis.zw+.5)))) discard;
        vec4 texel=sampleFrame(uv);
        float mask=radii.x>0.?clamp(.5-distanceToBox(pos),0.,1.):1.;
        color=texel*opacity*mask;
        return;
    }
#endif
    // Fractional layer translation. Keep all four taps inside this atlas slot.
    if(mode.x==1. && data.z>0.) {
        vec2 pos=floor(pixel)+.5-box.xy;
        if(any(lessThan(pos,vec2(0.))) || any(greaterThanEqual(pos,box.zw-box.xy))) discard;
        vec2 uv=clamp(pos-.5,vec2(0.),data.zw-1.);
        ivec2 lo=ivec2(floor(uv)+data.xy);
        ivec2 hi=min(lo+1,ivec2(data.xy+data.zw)-1);
        vec2 f=fract(uv);
        vec4 a=mix(texelFetch(source,lo,0),texelFetch(source,ivec2(hi.x,lo.y),0),f.x);
        vec4 b=mix(texelFetch(source,ivec2(lo.x,hi.y),0),texelFetch(source,hi,0),f.x);
        color=mix(a,b,f.y)*opacity;
        return;
    }
    if(mode.x==1. || mode.x==4.) {
        color=texelFetch(source,ivec2(floor(pixel-box.xy+data.xy)),0)*opacity;
        return;
    }
    float d=mode.x==0. && mode.z==0. && all(equal(radii,vec4(0.))) ? -1. : distanceToBox(pixel);
    float coverage=clamp(.5-d,0.,1.);
    // Clip, shadow and inner border are mutually exclusive secondary contours.
    vec4 innerBox=vec4(box.xy+data.xy,box.zw-data.zw);
    float secondary=0.;
    vec4 contour=innerBox;
    if(mode.x==6. || mode.x==2. || (mode.x!=3. && mode.x!=7. && any(greaterThan(data,vec4(0.))))){
        vec2 local=pixel;
        vec4 corners;
        if(mode.x==6.){
            contour=c1;
            corners=axis;
        }else if(mode.x==2.){
            contour=box+vec4(-data.ww,data.ww);
            local-=data.xy;
            corners=mix(vec4(0.),max(vec4(0.),radii+data.w),greaterThan(radii,vec4(0.)));
        }else{
            corners=max(vec4(0.),normalizedCorners(box,radii)-max(data.xzzx,data.yyww));
        }
        secondary=distanceToEdges(local,contour,corners);
    }
    if(mode.x==6.) {
        float clip=clamp(.5-secondary,0.,1.);
        color=c0*(coverage*clip);
        return;
    }
    if(mode.x==3.) {
        ivec2 xy=ivec2(floor(pixel-data.xy));
        if(viewport.y>0.) xy.y=int(data.z)-1-xy.y;
        float mask=mode.w>0.?coverage:1.;
        if(mode.z>0.) {
            float t=clamp((length(pixel-c0.xy)-c0.z)/(c0.w-c0.z),0.,1.);
            mask=coverage*mix(c1.x,c1.y,t);
        }
        float a=1.-opacity*mask;
        color=vec4(texelFetch(source,xy,0).rgb*a,a);
        return;
    }
    if(mode.x==2.) {
        float a=any(greaterThanEqual(contour.xy,contour.zw)) ? 0. : shadowCoverage(secondary,data.z);
        color=d<0.?vec4(0.):c0*a*opacity;
        return;
    }
    vec4 ink=border;
    if(mode.w>0.) {
        vec2 center=floor(pixel)+vec2(.5);
        vec4 dist=vec4(center.y-box.y,box.z-center.x,box.w-center.y,center.x-box.x);
        vec4 widths=data.yzwx;
        vec4 inks[4]=vec4[4](c0,c1,axis,border);
        int order[4]=int[4](0,2,1,3);
        float nearest=1.e30, nextDist=1.e30;
        int side=0, second=0;
        for(int k=0;k<4;k++){
            int i=order[k];
            if(widths[i]==0.) continue;
            float u=dist[i]/widths[i];
            if(u<=nearest) {
                nextDist=nearest;second=side;
                nearest=u;side=i;
            } else if(u<nextDist){nextDist=u;second=i;}
        }
        ink=inks[side];
        if(nextDist<1.e30 && side%2!=second%2){
            vec2 w=vec2(widths[side],widths[second]);
            float delta=(nextDist-nearest)*w.x*w.y/length(w);
            float weight=floor(min(1.,.5+delta)*255.+.5)/255.;
            ink=mix(inks[second],ink,weight);
        }
    }
    vec2 size=box.zw-box.xy;
    vec2 v=(axis.zw-axis.xy)*size;
    float t=clamp(dot(pixel-box.xy-axis.xy*size,v)/max(dot(v,v),1.e-20),0.,1.);
    if(mode.x==7.) {
        // Ganesh linear layout resolves ties before stop selection.
        if(data.w>0.)t+=0.00001;
        vec4 gradient=t<data.y ? mix(c0,c1,clamp((t-data.x)/(data.y-data.x),0.,1.))
            : mix(c1,border,clamp((t-data.y)/(data.z-data.y),0.,1.));
        ivec2 cell=ivec2(floor(pixel));
        int tile=clamp(int(ceil(abs(viewport.y)/128.))*32,256,512);
        cell.y%=tile-2;
        if(cell.y==tile-3)cell.y+=2;
        int order=orderedBits(cell.x)|(orderedBits(cell.y)<<1);
        float threshold=floor((float(order)+.5)*255./64.+.5)/255.;
        if(data.w>0. && gradient.a>0.)gradient.rgb=meshPixel(vec4(gradient.rgb/gradient.a+(threshold-.5)/255.,1.)).rgb*gradient.a;
        color=gradient*(coverage*opacity);
        return;
    }
    vec4 fill=mode.w>0.?vec4(0.):mix(c0,c1,t)*coverage;
    float insideCoverage=clamp(.5-d-mode.z,0.,1.);
    if(any(greaterThan(data,vec4(0.)))) {
        insideCoverage=any(greaterThanEqual(innerBox.xy,innerBox.zw)) ? 0. :
            clamp(.5-max(d,secondary),0.,1.);
    }
    vec4 edge=ink*(coverage-insideCoverage);
    color=(edge+fill*(1.-edge.a))*opacity;
}

#endif
