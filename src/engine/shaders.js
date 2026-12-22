// GLSL sources. Each entry is [vertex, fragment].
const HEAD = '#version 300 es\nprecision highp float; precision highp int; precision highp sampler2DShadow;\n';

// The sky colour is shared with fog and water, so distant land melts into the horizon.
const SKY = `
uniform vec3 uSunDir, uSunCol, uZenith, uHorizon; uniform float uNight, uTime;
float h21(vec2 p){ p=fract(p*vec2(123.34,456.21)); p+=dot(p,p+45.32); return fract(p.x*p.y); }
float vn(vec2 p){ vec2 i=floor(p),f=fract(p); f=f*f*(3.-2.*f);
  return mix(mix(h21(i),h21(i+vec2(1,0)),f.x),mix(h21(i+vec2(0,1)),h21(i+vec2(1,1)),f.x),f.y); }
vec3 skyBase(vec3 d){
  vec3 c=mix(uHorizon,uZenith,1.-exp(-max(d.y,0.)*4.));
  float s=max(dot(d,uSunDir),0.);
  return c+uSunCol*(pow(s,6.)*.10+pow(s,60.)*.22)*(1.-uNight*.8);
}`;

const LIGHT = `
uniform vec3 uEye, uAmbient; uniform mat4 uShadowMat; uniform sampler2DShadow uShadow;
uniform int uLightCount; uniform vec4 uLightPos[12]; uniform vec3 uLightCol[12]; uniform float uFog;
float shadow(vec3 w, vec3 n){
  vec4 p=uShadowMat*vec4(w+n*.12,1.); vec3 c=p.xyz*.5+.5;
  float edge=max(abs(p.x),abs(p.y)); if(edge>1.||c.z>1.) return 1.;
  float s=0.;
  for(int x=-1;x<=1;x++) for(int y=-1;y<=1;y++) s+=texture(uShadow,vec3(c.xy+vec2(x,y)/2048.,c.z-.0012));
  return mix(s/9.,1.,smoothstep(.85,1.,edge));
}
vec3 points(vec3 w, vec3 n){
  vec3 sum=vec3(0);
  for(int i=0;i<uLightCount;i++){
    vec3 d=uLightPos[i].xyz-w; float l=length(d), a=clamp(1.-l/uLightPos[i].w,0.,1.);
    sum+=uLightCol[i]*a*a*(.35+.65*max(dot(n,d/l),0.));
  }
  return sum;
}
vec3 fog(vec3 c, vec3 w){
  vec3 v=w-uEye; float d=length(v);
  float f=1.-exp(-pow(d*uFog,1.6));
  f=max(f,(1.-exp(-d*.012))*.45*smoothstep(9.,0.,w.y)); // low mist
  return mix(c,skyBase(normalize(vec3(v.x,max(v.y,0.)*.5,v.z))),clamp(f,0.,1.));
}`;

const INSTANCED = `
layout(location=0) in vec3 aPos; layout(location=1) in vec3 aNormal;
layout(location=2) in vec3 aColor; layout(location=3) in vec2 aExtra;
layout(location=4) in mat4 iModel; layout(location=8) in vec4 iTint;
uniform float uTime;
vec3 place(){
  vec3 w=(iModel*vec4(aPos,1.)).xyz; float s=aExtra.x;
  w.xz+=s*vec2(sin(uTime*1.7+w.x*.35+w.z*.2)+.4*sin(uTime*4.1+w.x*1.3),cos(uTime*1.3+w.z*.4))*.16;
  return w;
}`;

const FULLSCREEN = HEAD + `out vec2 vU;
void main(){ vU=vec2((gl_VertexID<<1)&2,gl_VertexID&2); gl_Position=vec4(vU*2.-1.,1.,1.); }`;

export const shaders = {
  main: [HEAD + INSTANCED + `
uniform mat4 uViewProj; out vec3 vW, vN, vC; out float vGlow, vAlpha;
void main(){ vec3 w=place(); vW=w; vN=normalize(mat3(iModel)*aNormal); vC=aColor*iTint.rgb; vGlow=aExtra.y; vAlpha=iTint.a; gl_Position=uViewProj*vec4(w,1.); }`,
  HEAD + SKY + LIGHT + `
in vec3 vW, vN, vC; in float vGlow, vAlpha; out vec4 o;
void main(){
  vec3 n=normalize(vN), v=normalize(uEye-vW); float sh=shadow(vW,n);
  vec3 l=uAmbient*mix(vec3(.55,.5,.55),vec3(1.),n.y*.5+.5);
  l+=uSunCol*max(dot(n,uSunDir),0.)*sh+points(vW,n);
  l+=uSunCol*.18*pow(1.-max(dot(n,v),0.),3.)*sh;
  o=vec4(fog(vC*l+vC*vGlow,vW),vAlpha);
}`],

  shadow: [HEAD + INSTANCED + 'uniform mat4 uShadowMat; void main(){ gl_Position=uShadowMat*vec4(place(),1.); }',
    HEAD + 'void main(){}'],

  // Water reuses the mesh layout; aColor.r carries water depth in metres.
  water: [HEAD + INSTANCED + `
uniform mat4 uViewProj; out vec3 vW; out float vDepth;
void main(){ vec3 w=(iModel*vec4(aPos,1.)).xyz; vDepth=aColor.r; w.y+=(sin(w.x*.4+uTime)+sin(w.z*.33-uTime*.8))*.05; vW=w; gl_Position=uViewProj*vec4(w,1.); }`,
  HEAD + SKY + LIGHT + `
in vec3 vW; in float vDepth; out vec4 o;
void main(){
  vec2 p=vW.xz; float t=uTime*.35;
  vec2 g=vec2(vn(p*.9+t)-vn(p*.9+t+vec2(.35,0)),vn(p*.9-t)-vn(p*.9-t+vec2(0,.35)));
  g+=.6*vec2(vn(p*2.3-t*2.)-.5,vn(p*2.1+t*2.)-.5);
  float calm=exp(-length(uEye-vW)*.012);
  vec3 n=normalize(vec3(g.x*.32*calm,1.,g.y*.32*calm)), v=normalize(uEye-vW), r=reflect(-v,n); r.y=abs(r.y);
  float fr=.04+.96*pow(1.-max(dot(n,v),0.),5.), d=max(vDepth,0.), sh=shadow(vW,vec3(0,1,0));
  vec3 lit=uAmbient+uSunCol*.6*sh+points(vW,n);
  vec3 body=mix(vec3(.05,.34,.36),vec3(.012,.075,.14),1.-exp(-d*.35))*lit;
  vec3 c=mix(body,skyBase(r),fr*.85)+uSunCol*pow(max(dot(r,uSunDir),0.),220.)*3.*sh;
  float wave=sin(d*5.-uTime*1.6+vn(p*.7)*4.)*.5+.5;
  float foam=(1.-smoothstep(0.,.9,d))*smoothstep(.45,.75,wave*.6+vn(p*2.6+t)*.5)+(1.-smoothstep(.02,.16,d));
  c=mix(c,lit*.8,clamp(foam,0.,1.)*.75);
  o=vec4(fog(c,vW),mix(.55,.97,1.-exp(-d*.9)));
}`],

  sky: [FULLSCREEN, HEAD + SKY + `
in vec2 vU; uniform mat4 uInvView; uniform vec2 uProj; uniform vec3 uTrueSun, uAmbient; out vec4 o;
void main(){
  vec3 d=normalize(mat3(uInvView)*vec3((vU*2.-1.)*uProj,-1.)), c=skyBase(d);
  c+=vec3(1.,.72,.42)*smoothstep(.9992,.9995,dot(d,uTrueSun))*7.*(1.-uNight);
  if(d.y>0.){
    vec2 q=d.xz/(d.y+.12);
    float cl=vn(q*1.3+uTime*.006)*.55+vn(q*2.9-uTime*.01)*.3+vn(q*6.1)*.15;
    c=mix(c,mix(uHorizon*1.05,uSunCol*.5+uAmbient,.35),smoothstep(.5,.78,cl)*.6*smoothstep(0.,.18,d.y));
    vec2 sp=vec2(atan(d.x,d.z)*40.,asin(d.y)*46.); float st=h21(floor(sp));
    c+=uNight*step(.982,st)*(1.-smoothstep(0.,.34,length(fract(sp)-.5)))*(.5+.5*sin(uTime*2.+st*900.))*vec3(.8,.9,1.2);
  }
  float md=dot(d,-uTrueSun);
  c+=uNight*(smoothstep(.9986,.999,md)*vec3(1.3,1.25,1.1)+pow(max(md,0.),80.)*vec3(.12,.14,.2));
  o=vec4(c,1.);
}`],

  // Camera-facing soft particles.
  particle: [HEAD + `
layout(location=0) in vec2 aCorner; layout(location=1) in vec4 iPosSize; layout(location=2) in vec4 iColor;
uniform mat4 uViewProj; uniform vec3 uRight, uUp; out vec2 vP; out vec4 vC;
void main(){ vP=aCorner; vC=iColor; gl_Position=uViewProj*vec4(iPosSize.xyz+(uRight*aCorner.x+uUp*aCorner.y)*iPosSize.w,1.); }`,
  HEAD + 'in vec2 vP; in vec4 vC; out vec4 o; void main(){ float a=1.-smoothstep(.2,1.,length(vP)); o=vec4(vC.rgb*a,a*vC.a); }'],

  blur: [FULLSCREEN, HEAD + `in vec2 vU; uniform sampler2D uTex; uniform vec2 uDir; uniform float uCut; out vec4 o;
void main(){
  vec3 s=vec3(0); float w[5]=float[](.227,.194,.121,.054,.016);
  for(int i=-4;i<=4;i++) s+=max(min(texture(uTex,vU+uDir*float(i)).rgb,vec3(8.))-uCut,0.)*w[abs(i)];
  o=vec4(s,1.);
}`],

  final: [FULLSCREEN, HEAD + `in vec2 vU; uniform sampler2D uTex, uBloom; uniform float uHurt; out vec4 o;
void main(){
  vec3 c=(texture(uTex,vU).rgb+texture(uBloom,vU).rgb*.75)*1.12;
  c=(c*(2.51*c+.03))/(c*(2.43*c+.59)+.14); c=pow(clamp(c,0.,1.),vec3(1./2.2));
  c=mix(vec3(dot(c,vec3(.3,.6,.1))),c,1.14);
  vec2 q=vU-.5; float v=dot(q,q); c*=1.-v*.55;
  o=vec4(mix(c,vec3(.55,.05,.08),uHurt*smoothstep(.12,.5,v)),1.);
}`],
};
