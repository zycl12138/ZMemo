import { CLIPS, type Clip, type ClipId, type Motion, type Rotor } from './clips';

/**
 * One hidden WebGL canvas per webview bends the photos; each sprite then copies the result into its
 * own 2D canvas. Sharing it avoids the browser's limit on live WebGL contexts, and when WebGL is
 * missing or lost the sprite simply shows the still photo.
 */

const VERT = `attribute vec2 a;varying vec2 v;void main(){v=vec2(a.x*.5+.5,.5-a.y*.5);gl_Position=vec4(a,0.,1.);}`;

const FRAG = `precision highp float;
varying vec2 v;
uniform sampler2D body,lid;
uniform vec4 rp[4];   // pivot.xy, center.xy
uniform vec4 rq[4];   // radius.xy, angle, bend
uniform vec2 wave;    // tail phase, 1 = this is the tail-only back layer
uniform vec4 chest;
uniform float breath,blink,hasLid;
uniform vec4 eye[2];
uniform vec2 slope;
uniform vec3 pose;    // rotate, shift.xy
uniform vec2 scale;
const float ASP=.866667;
vec2 spin(vec2 p,vec2 c,float a){float s=sin(a),k=cos(a);vec2 d=p-c;d.y*=ASP;return c+vec2(k*d.x+s*d.y,(-s*d.x+k*d.y)/ASP)-p;}
vec2 rotor(vec2 p,vec4 P,vec4 Q,float ph){
  float e=length((p-P.zw)/Q.xy);float w=1.-smoothstep(.55,1.25,e);
  float a=Q.z;
  if(Q.w>0.){vec2 d=p-P.xy;d.y*=ASP;float s=clamp(length(d)/Q.w,0.,1.15);a*=ph>-90.?sin(ph-1.9*s)*(.15+s)*s:s*s;}
  return spin(p,P.xy,a)*w;
}
void main(){
  vec2 foot=vec2(.5,.985);
  vec2 p=v-pose.yz;p=foot+(p-foot)/scale;p+=spin(p,foot,pose.x);
  vec2 d=rotor(p,rp[3],rq[3],wave.x);
  if(wave.y<.5){
    d+=rotor(p,rp[0],rq[0],-99.)+rotor(p,rp[1],rq[1],-99.)+rotor(p,rp[2],rq[2],-99.);
    vec2 c=(p-chest.xy)/chest.zw;float g=exp(-dot(c,c));
    d-=(p-chest.xy)*g*.035*breath;d.y+=.006*breath*g;
  }
  vec2 q=p+d;
  vec4 col=texture2D(body,q);
  if(hasLid>.5&&blink>.01){
    vec4 L=texture2D(lid,q);float m=0.,line=0.;
    for(int i=0;i<2;i++){
      vec4 E=eye[i];if(E.z<=0.)continue;
      float nx=(q.x-E.x)/(E.z*1.2);if(abs(nx)>1.25)continue;
      float cv=pow(clamp(1.-nx*nx,0.,1.),.6);float y=q.y-E.y-(i==0?slope.x:slope.y)*(q.x-E.x);
      if(abs(y)>E.w*2.)continue;
      float mid=E.w*(.18+.36*cv);float up=mix(-E.w*1.45*cv,mid,blink);float lo=mix(E.w*1.4*cv,mid,blink*blink);
      float f=.004;float k=max(1.-smoothstep(-f,f,y-up),smoothstep(-f,f,y-lo));
      m=max(m,k*min(1.,blink*5.));
      float wd=.0032+.002*cv;float z=(y-up)/wd;line=max(line,exp(-z*z)*smoothstep(0.,.55,1.-abs(nx))*min(1.,blink*3.)*.78);
    }
    float s=m*L.a;col.rgb=col.rgb*(1.-s)+L.rgb*(m*col.a);
    col.rgb=mix(col.rgb,vec3(.20,.125,.075)*col.a,line);
  }
  gl_FragColor=col;
}`;

interface Gl {
  canvas: HTMLCanvasElement;
  gl: WebGLRenderingContext;
  at: (name: string) => WebGLUniformLocation | null;
  textures: Map<string, WebGLTexture>;
}

let shared: Gl | null | undefined;
const images = new Map<string, Promise<HTMLImageElement>>();

function loadImage(src: string): Promise<HTMLImageElement> {
  let pending = images.get(src);
  if (!pending) {
    pending = new Promise<HTMLImageElement>((resolve, reject) => {
      const img = new Image();
      img.onload = () => resolve(img);
      img.onerror = () => {
        images.delete(src);
        reject(new Error(`cannot load ${src}`));
      };
      img.src = src;
    });
    images.set(src, pending);
  }
  return pending;
}

function createGl(): Gl | null {
  const canvas = document.createElement('canvas');
  const gl = canvas.getContext('webgl', {
    alpha: true,
    antialias: false,
    depth: false,
    premultipliedAlpha: true,
    powerPreference: 'low-power'
  });
  if (!gl) return null;
  const compile = (type: number, source: string): WebGLShader | null => {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (gl.getShaderParameter(shader, gl.COMPILE_STATUS)) return shader;
    console.warn('[ZMemo] pet shader:', gl.getShaderInfoLog(shader));
    return null;
  };
  const vs = compile(gl.VERTEX_SHADER, VERT);
  const fs = compile(gl.FRAGMENT_SHADER, FRAG);
  const program = gl.createProgram();
  if (!vs || !fs || !program) return null;
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) return null;
  gl.useProgram(program);
  gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const a = gl.getAttribLocation(program, 'a');
  gl.enableVertexAttribArray(a);
  gl.vertexAttribPointer(a, 2, gl.FLOAT, false, 0, 0);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  const locations = new Map<string, WebGLUniformLocation | null>();
  const at = (name: string): WebGLUniformLocation | null => {
    if (!locations.has(name)) locations.set(name, gl.getUniformLocation(program, name));
    return locations.get(name) ?? null;
  };
  gl.uniform1i(at('body'), 0);
  gl.uniform1i(at('lid'), 1);
  canvas.addEventListener('webglcontextlost', () => {
    // Rebuilt from scratch on the next draw.
    shared = undefined;
  });
  return { canvas, gl, at, textures: new Map() };
}

function getGl(): Gl | null {
  if (shared === undefined) shared = createGl();
  return shared;
}

function bindTexture(g: Gl, unit: number, src: string, img: HTMLImageElement): void {
  const { gl } = g;
  gl.activeTexture(unit === 0 ? gl.TEXTURE0 : gl.TEXTURE1);
  const known = g.textures.get(src);
  if (known) {
    gl.bindTexture(gl.TEXTURE_2D, known);
    return;
  }
  const tex = gl.createTexture();
  if (!tex) return;
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, img);
  // 512x512 textures: mipmaps keep the fur calm at 42px as well as at 180px.
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  g.textures.set(src, tex);
}

export interface LoadedClip {
  clip: Clip;
  body: HTMLImageElement;
  lid: HTMLImageElement | null;
  back: HTMLImageElement | null;
}

export async function loadClip(id: ClipId): Promise<LoadedClip> {
  const clip = CLIPS[id];
  const [body, lid, back] = await Promise.all([
    loadImage(clip.src),
    clip.lid ? loadImage(clip.lid) : null,
    clip.back ? loadImage(clip.back) : null
  ]);
  return { clip, body, lid, back };
}

const RAD = Math.PI / 180;

/** Draw one frame. Returns false when only the still photo could be shown. */
export function drawClip(target: HTMLCanvasElement, loaded: LoadedClip, m: Motion): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  const g = getGl();
  if (!g || g.gl.isContextLost()) {
    ctx.clearRect(0, 0, width, height);
    if (loaded.back) ctx.drawImage(loaded.back, 0, 0, width, height);
    ctx.drawImage(loaded.body, 0, 0, width, height);
    return false;
  }

  const { gl, at, canvas } = g;
  const { clip } = loaded;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  gl.viewport(0, 0, width, height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);

  const rp = new Float32Array(16);
  const rq = new Float32Array(16);
  const put = (i: number, r: Rotor | undefined, degrees: number): void => {
    if (!r) {
      rp.set([0, 0, 9, 9], i * 4);
      rq.set([1, 1, 0, 0], i * 4);
      return;
    }
    rp.set([...r.pivot, ...r.center], i * 4);
    rq.set([...r.radius, degrees * RAD, r.bend], i * 4);
  };
  put(0, clip.head, m.head);
  put(1, clip.ear, m.ear);
  put(2, clip.paw, m.paw);
  put(3, clip.tail, m.tailAmp);
  gl.uniform4fv(at('rp[0]'), rp);
  gl.uniform4fv(at('rq[0]'), rq);
  gl.uniform4fv(at('chest'), clip.chest);
  gl.uniform1f(at('breath'), m.breath);
  gl.uniform1f(at('blink'), m.blink);
  gl.uniform3f(at('pose'), m.rotate * RAD, m.shiftX, m.shiftY);
  gl.uniform2f(at('scale'), m.scaleX, m.scaleY);
  const eyes = new Float32Array(8);
  clip.eyes.forEach((e, i) => eyes.set(e.slice(0, 4), i * 4));
  gl.uniform4fv(at('eye[0]'), eyes);
  gl.uniform2f(at('slope'), clip.eyes[0]?.[4] ?? 0, clip.eyes[1]?.[4] ?? 0);

  if (loaded.back && clip.back) {
    bindTexture(g, 0, clip.back, loaded.back);
    gl.uniform1f(at('hasLid'), 0);
    gl.uniform2f(at('wave'), m.tailPhase, 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    // The body layer of this photo has no tail of its own.
    rq[14] = 0;
    gl.uniform4fv(at('rq[0]'), rq);
  }
  bindTexture(g, 0, clip.src, loaded.body);
  if (loaded.lid && clip.lid) bindTexture(g, 1, clip.lid, loaded.lid);
  gl.uniform1f(at('hasLid'), loaded.lid ? 1 : 0);
  gl.uniform2f(at('wave'), m.tailPhase, 0);
  gl.drawArrays(gl.TRIANGLES, 0, 3);

  ctx.clearRect(0, 0, width, height);
  ctx.drawImage(canvas, 0, 0);
  return true;
}
