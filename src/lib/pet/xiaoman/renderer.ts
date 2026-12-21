import {
  CLIPS,
  GROUND_Y,
  WALK_FRAME_COUNT,
  WALK_FRAME_SRCS,
  type Clip,
  type ClipId,
  type Motion,
  type Rotor
} from './clips';
import {
  MESH_GRID_INDICES,
  MESH_STRIDE_FLOATS,
  MESH_VERTS_COUNT,
  buildMorphMeshBuffer,
  fillIdentityMeshBuffer,
  type Keypoint
} from './morph';

/**
 * One hidden WebGL1 canvas per webview bends the photos and drives 17-keypoint TPS mesh morphs;
 * each sprite copies the result into its own 2D canvas. Sharing one context avoids browser limits
 * on live WebGL contexts, and when WebGL is unavailable or lost the sprite falls back to 2D stills.
 * Strictly WebGL1 + GLSL ES 1.00 for Safari 15 compatibility.
 */

const POSE_VERT = `attribute vec2 a;varying vec2 v;void main(){v=vec2(a.x*.5+.5,.5-a.y*.5);gl_Position=vec4(a,0.,1.);}`;

const POSE_FRAG = `precision highp float;
varying vec2 v;
uniform sampler2D body,lid;
uniform vec4 rp[4];   // pivot.xy, center.xy
uniform vec4 rq[4];   // radius.xy, angle, bend
uniform vec2 wave;    // tail phase, 1 = separate tail-only back layer
uniform vec4 chest;
uniform float breath,blink,hasLid,liftY,tailDroop,noBottomClip,trot;
uniform vec4 eye[2];
uniform vec2 slope;
uniform vec3 pose;    // rotate, shift.xy
uniform vec2 scale;
const float ASP=0.866667;
vec2 spin(vec2 p,vec2 c,float a){float s=sin(a),k=cos(a);vec2 d=p-c;d.y*=ASP;return c+vec2(k*d.x+s*d.y,(-s*d.x+k*d.y)/ASP)-p;}
vec2 rotor(vec2 p,vec4 P,vec4 Q,float ph){
  float e=length((p-P.zw)/Q.xy);float w=1.-smoothstep(.55,1.25,e);
  float a=Q.z;
  if(Q.w>0.){vec2 d=p-P.xy;d.y*=ASP;float s=clamp(length(d)/Q.w,0.,1.15);a*=ph>-90.?sin(ph-1.9*s)*(.15+s)*s:s*s;}
  return spin(p,P.xy,a)*w;
}
void main(){
  vec2 foot=vec2(.5,${GROUND_Y.toFixed(4)});
  vec2 p=v-pose.yz;
  p=foot+(p-foot)/scale;
  // Fade the forward lean out below the chest so planted front paws stay above the floor.
  float lean=1.0-trot*smoothstep(0.76,foot.y,p.y);
  p+=spin(p,foot,pose.x*lean);
  p.y-=liftY;
  vec2 d=vec2(0.);
  if(wave.y>.5){
    // Separate back layer ONLY (stand-tail.webp): physical droop rotation around tail base -> zero body shear!
    vec2 piv=rp[3].xy;
    vec2 pD=p+spin(p,piv,tailDroop);
    float droopK=clamp(abs(tailDroop)/1.35,0.,1.);
    pD=piv+(pD-piv)/mix(1.,0.82,droopK);
    d=(pD-p)+rotor(pD,rp[3],rq[3],wave.x);
  }else{
    d=rotor(p,rp[3],rq[3],wave.x)+rotor(p,rp[0],rq[0],-99.)+rotor(p,rp[1],rq[1],-99.)+rotor(p,rp[2],rq[2],-99.);
    vec2 c=(p-chest.xy)/chest.zw;float g=exp(-dot(c,c));
    d-=(p-chest.xy)*g*.035*breath;d.y+=.006*breath*g;
  }
  vec2 q=p+d;
  // Unconditional clamped texture lookup prevents mipmap derivative dashed-outline artifacts!
  vec2 qc=clamp(q,vec2(0.001),vec2(0.999));
  vec4 col=texture2D(body,qc);
  vec4 L=texture2D(lid,qc);
  float inTex=smoothstep(0.0,0.002,q.x)*smoothstep(0.0,0.002,1.0-q.x)
             *smoothstep(0.0,0.002,q.y)*smoothstep(0.0,0.002,1.0-q.y);
  float botMask=mix(smoothstep(0.019,0.023,1.0-v.y),1.0,noBottomClip);
  float inCan=smoothstep(0.019,0.023,v.x)*smoothstep(0.019,0.023,1.0-v.x)
             *smoothstep(0.019,0.023,v.y)*botMask;
  col*=inTex*inCan;
  if(hasLid>.5&&blink>.01){
    float m=0.,line=0.;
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

const MESH_VERT = `attribute vec2 a_pos;
attribute vec2 a_uvA;
attribute vec2 a_uvB;
varying vec2 v_pos;
varying vec2 v_uvA;
varying vec2 v_uvB;
void main(){
  v_pos=a_pos;
  v_uvA=a_uvA;
  v_uvB=a_uvB;
  gl_Position=vec4(a_pos.x*2.0-1.0,1.0-a_pos.y*2.0,0.0,1.0);
}`;

const MESH_FRAG = `precision highp float;
varying vec2 v_pos;
varying vec2 v_uvA;
varying vec2 v_uvB;
uniform sampler2D texA,texB;
uniform float blend,useTightOuter,noBottomClip;
void main(){
  vec2 cAuv=clamp(v_uvA,vec2(0.001),vec2(0.999));
  vec2 cBuv=clamp(v_uvB,vec2(0.001),vec2(0.999));
  vec4 A=texture2D(texA,cAuv);
  vec4 B=texture2D(texB,cBuv);
  float inA=smoothstep(0.0,0.003,v_uvA.x)*smoothstep(0.0,0.003,1.0-v_uvA.x)
           *smoothstep(0.0,0.003,v_uvA.y)*smoothstep(0.0,0.003,1.0-v_uvA.y);
  float inB=smoothstep(0.0,0.003,v_uvB.x)*smoothstep(0.0,0.003,1.0-v_uvB.x)
           *smoothstep(0.0,0.003,v_uvB.y)*smoothstep(0.0,0.003,1.0-v_uvB.y);
  A*=inA;
  B*=inB;

  float aA=A.a,aB=B.a;
  vec3 cA=A.rgb/max(aA,1e-4);
  vec3 cB=B.rgb/max(aB,1e-4);

  // Overlapping cat body ALWAYS stays 100% solid (overlap = min(aA,aB)), NEVER chopped!
  // For TPS-warped upright pairs (useTightOuter=1), outer-only unmatched fringe exits over [0.36..0.56]
  // and enters over [0.42..0.62]: translucent window stays <=2 frames while overlapping cleanly at midpoint
  // so no hole or missing paw can ever open!
  float overlap=min(aA,aB);
  float onlyA=max(0.0,aA-aB);
  float onlyB=max(0.0,aB-aA);
  float kA=1.0-smoothstep(0.36,0.56,blend);
  float kB=smoothstep(0.42,0.62,blend);
  float aTight=clamp(overlap+onlyA*kA+onlyB*kB,0.0,1.0);
  float sSoft=smoothstep(0.05,0.95,blend);
  float aSoft=clamp(max(mix(aA,aB,sSoft),overlap),0.0,1.0);
  float aOut=mix(aSoft,aTight,useTightOuter);

  float sRgb=smoothstep(0.08,0.92,blend);
  float wA=aA*(1.0-sRgb);
  float wB=aB*sRgb;
  vec3 rgb=(cA*wA+cB*wB)/max(wA+wB,1e-4);

  float botMask=mix(smoothstep(0.019,0.023,1.0-v_pos.y),1.0,noBottomClip);
  float inCan=smoothstep(0.019,0.023,v_pos.x)*smoothstep(0.019,0.023,1.0-v_pos.x)
             *smoothstep(0.019,0.023,v_pos.y)*botMask;
  aOut*=inCan;
  gl_FragColor=vec4(rgb*aOut,aOut);
}`;

interface CompiledProgram {
  program: WebGLProgram;
  at: (name: string) => WebGLUniformLocation | null;
}

interface Gl {
  canvas: HTMLCanvasElement;
  gl: WebGLRenderingContext;
  poseP: CompiledProgram;
  meshP: CompiledProgram;
  poseALoc: number;
  meshPosLoc: number;
  meshUvALoc: number;
  meshUvBLoc: number;
  triVbo: WebGLBuffer;
  meshVbo: WebGLBuffer;
  meshIbo: WebGLBuffer;
  dynTexA: WebGLTexture;
  dynTexB: WebGLTexture;
  lastDynA: HTMLCanvasElement | null;
  lastDynAVer: number;
  lastDynAW: number;
  lastDynAH: number;
  lastDynB: HTMLCanvasElement | null;
  lastDynBVer: number;
  lastDynBW: number;
  lastDynBH: number;
  textures: Map<string, WebGLTexture>;
  walkTextureKeys: Set<string>;
}

let shared: Gl | null | undefined;
const images = new Map<string, Promise<HTMLImageElement>>();
let walkFramesCache: HTMLImageElement[] | null = null;
let walkFramesPromise: Promise<HTMLImageElement[]> | null = null;
const MESH_BUF = new Float32Array(MESH_VERTS_COUNT * MESH_STRIDE_FLOATS);
const RP_BUF = new Float32Array(16);
const RQ_BUF = new Float32Array(16);
const EYE_BUF = new Float32Array(8);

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

function compileProgram(
  gl: WebGLRenderingContext,
  vsSrc: string,
  fsSrc: string
): CompiledProgram | null {
  const compile = (type: number, source: string): WebGLShader | null => {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (gl.getShaderParameter(shader, gl.COMPILE_STATUS)) return shader;
    console.warn('[ZMemo] pet shader:', gl.getShaderInfoLog(shader));
    gl.deleteShader(shader);
    return null;
  };
  const vs = compile(gl.VERTEX_SHADER, vsSrc);
  const fs = compile(gl.FRAGMENT_SHADER, fsSrc);
  const program = gl.createProgram();
  if (!vs || !fs || !program) {
    if (vs) gl.deleteShader(vs);
    if (fs) gl.deleteShader(fs);
    if (program) gl.deleteProgram(program);
    return null;
  }
  gl.attachShader(program, vs);
  gl.attachShader(program, fs);
  gl.linkProgram(program);
  gl.deleteShader(vs);
  gl.deleteShader(fs);
  if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
    gl.deleteProgram(program);
    return null;
  }
  const locations = new Map<string, WebGLUniformLocation | null>();
  const at = (name: string): WebGLUniformLocation | null => {
    if (!locations.has(name)) locations.set(name, gl.getUniformLocation(program, name));
    return locations.get(name) ?? null;
  };
  return { program, at };
}

function createDynTex(gl: WebGLRenderingContext): WebGLTexture | null {
  const tex = gl.createTexture();
  if (!tex) return null;
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  return tex;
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

  const poseP = compileProgram(gl, POSE_VERT, POSE_FRAG);
  const meshP = compileProgram(gl, MESH_VERT, MESH_FRAG);
  const triVbo = gl.createBuffer();
  const meshVbo = gl.createBuffer();
  const meshIbo = gl.createBuffer();
  const dynTexA = createDynTex(gl);
  const dynTexB = createDynTex(gl);
  if (!poseP || !meshP || !triVbo || !meshVbo || !meshIbo || !dynTexA || !dynTexB) {
    if (poseP) gl.deleteProgram(poseP.program);
    if (meshP) gl.deleteProgram(meshP.program);
    if (triVbo) gl.deleteBuffer(triVbo);
    if (meshVbo) gl.deleteBuffer(meshVbo);
    if (meshIbo) gl.deleteBuffer(meshIbo);
    if (dynTexA) gl.deleteTexture(dynTexA);
    if (dynTexB) gl.deleteTexture(dynTexB);
    return null;
  }

  gl.bindBuffer(gl.ARRAY_BUFFER, triVbo);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);

  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, meshIbo);
  gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, MESH_GRID_INDICES, gl.STATIC_DRAW);

  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);

  const poseALoc = gl.getAttribLocation(poseP.program, 'a');
  const meshPosLoc = gl.getAttribLocation(meshP.program, 'a_pos');
  const meshUvALoc = gl.getAttribLocation(meshP.program, 'a_uvA');
  const meshUvBLoc = gl.getAttribLocation(meshP.program, 'a_uvB');

  canvas.addEventListener('webglcontextlost', (ev) => {
    ev.preventDefault();
    if (shared?.canvas === canvas) shared = undefined;
  });
  canvas.addEventListener('webglcontextrestored', () => {
    if (shared?.canvas === canvas) shared = undefined;
  });

  return {
    canvas,
    gl,
    poseP,
    meshP,
    poseALoc,
    meshPosLoc,
    meshUvALoc,
    meshUvBLoc,
    triVbo,
    meshVbo,
    meshIbo,
    dynTexA,
    dynTexB,
    lastDynA: null,
    lastDynAVer: -1,
    lastDynAW: 0,
    lastDynAH: 0,
    lastDynB: null,
    lastDynBVer: -1,
    lastDynBW: 0,
    lastDynBH: 0,
    textures: new Map(),
    walkTextureKeys: new Set()
  };
}

export function ensureSharedWebgl(): Gl | null {
  if (shared && shared.gl.isContextLost()) {
    shared = undefined;
  }
  if (shared === undefined) shared = createGl();
  return shared;
}

function getGl(): Gl | null {
  return ensureSharedWebgl();
}

function bindTexture(
  g: Gl,
  unit: number,
  src: string,
  img: HTMLImageElement,
  isWalkFrame = false
): void {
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
  // 512x512 textures: mipmaps keep fur crisp at 42px as well as 180px.
  gl.generateMipmap(gl.TEXTURE_2D);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  g.textures.set(src, tex);
  if (isWalkFrame) g.walkTextureKeys.add(src);
}

export interface LoadedClip {
  id: ClipId;
  clip: Clip;
  body: HTMLImageElement;
  lid: HTMLImageElement | null;
  back: HTMLImageElement | null;
}

const loadedClipCache = new Map<ClipId, LoadedClip>();

export function getCachedClip(id: ClipId): LoadedClip | null {
  return loadedClipCache.get(id) ?? null;
}

export async function loadClip(id: ClipId): Promise<LoadedClip> {
  if (id === 'walk' || id === 'trot') {
    const frames = await loadWalkFrames();
    const clip = CLIPS[id];
    const loaded: LoadedClip = { id, clip, body: frames[5] ?? frames[0], lid: null, back: null };
    loadedClipCache.set(id, loaded);
    return loaded;
  }
  const cached = loadedClipCache.get(id);
  if (cached) return cached;
  const clip = CLIPS[id];
  const [body, lid, back] = await Promise.all([
    loadImage(clip.src),
    clip.lid ? loadImage(clip.lid) : null,
    clip.back ? loadImage(clip.back) : null
  ]);
  const loaded: LoadedClip = { id, clip, body, lid, back };
  loadedClipCache.set(id, loaded);
  return loaded;
}

/** Lazy-load & decode the 23 walk WebPs ONLY on first walk/trot request. */
export async function loadWalkFrames(): Promise<HTMLImageElement[]> {
  if (walkFramesCache) return walkFramesCache;
  if (!walkFramesPromise) {
    walkFramesPromise = Promise.all(WALK_FRAME_SRCS.map((src) => loadImage(src)))
      .then((imgs) => {
        walkFramesCache = imgs;
        return imgs;
      })
      .catch((err) => {
        walkFramesPromise = null;
        throw err;
      });
  }
  return walkFramesPromise;
}

export function isWalkFramesReady(): boolean {
  return walkFramesCache !== null && walkFramesCache.length === WALK_FRAME_COUNT;
}

export function getWalkFrameImage(idx: number): HTMLImageElement | null {
  if (!walkFramesCache || walkFramesCache.length === 0) return null;
  const i = ((idx % walkFramesCache.length) + walkFramesCache.length) % walkFramesCache.length;
  return walkFramesCache[i] ?? null;
}

/**
 * Release all 23 walk frame GPU textures & decoded image cache when Xiaoman stays off walk/trot
 * for an idle period or becomes hidden/asleep, dropping VRAM straight back to pre-walk baseline.
 */
export function releaseWalkTextures(): number {
  let released = 0;
  if (shared && !shared.gl.isContextLost()) {
    const { gl, textures, walkTextureKeys } = shared;
    for (const key of walkTextureKeys) {
      const tex = textures.get(key);
      if (tex) {
        gl.deleteTexture(tex);
        textures.delete(key);
        released += 1;
      }
    }
    walkTextureKeys.clear();
  }
  for (const src of WALK_FRAME_SRCS) {
    images.delete(src);
  }
  walkFramesCache = null;
  walkFramesPromise = null;
  loadedClipCache.delete('walk');
  loadedClipCache.delete('trot');
  return released;
}

/**
 * Release ALL shared WebGL1 GPU resources (walk + static textures, buffers, programs,
 * and the shared WebGL context itself) when the last XiaomanSprite unmounts.
 * Calling `ensureSharedWebgl()` later cleanly recreates everything lazily.
 */
export function releaseXiaomanGpuResources(): void {
  releaseWalkTextures();
  const g = shared;
  shared = undefined;
  if (!g) return;
  const { gl } = g;
  if (!gl.isContextLost()) {
    for (const tex of g.textures.values()) {
      gl.deleteTexture(tex);
    }
    g.textures.clear();
    g.walkTextureKeys.clear();
    gl.deleteTexture(g.dynTexA);
    gl.deleteTexture(g.dynTexB);
    gl.deleteBuffer(g.triVbo);
    gl.deleteBuffer(g.meshVbo);
    gl.deleteBuffer(g.meshIbo);
    gl.deleteProgram(g.poseP.program);
    gl.deleteProgram(g.meshP.program);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
  }
  g.lastDynA = null;
  g.lastDynAVer = -1;
  g.lastDynAW = 0;
  g.lastDynAH = 0;
  g.lastDynB = null;
  g.lastDynBVer = -1;
  g.lastDynBW = 0;
  g.lastDynBH = 0;
  g.canvas.width = 0;
  g.canvas.height = 0;
}

export interface VramEstimate {
  webglActive: boolean;
  totalTextures: number;
  staticTextures: number;
  walkTextures: number;
  walkImagesDecoded: number;
  /** Approximate GPU VRAM in MB (each 512x512 RGBA8 mipmapped texture ≈ 1.333 MB). */
  estimatedVramMb: number;
}

export function getVramEstimate(): VramEstimate {
  const g = shared;
  const active = Boolean(g && !g.gl.isContextLost());
  const total = active && g ? g.textures.size : 0;
  const walk = active && g ? g.walkTextureKeys.size : 0;
  const stat = Math.max(0, total - walk);
  const perTexMb = (512 * 512 * 4 * 1.3333) / (1024 * 1024);
  const dynMb = active ? (2 * 256 * 256 * 4) / (1024 * 1024) : 0;
  return {
    webglActive: active,
    totalTextures: total,
    staticTextures: stat,
    walkTextures: walk,
    walkImagesDecoded: walkFramesCache ? walkFramesCache.length : 0,
    estimatedVramMb: Number((total * perTexMb + dynMb).toFixed(2))
  };
}

const RAD = Math.PI / 180;

/** Draw one clip frame onto `target`. Returns false when only the 2D static fallback could be drawn. */
export function drawClip(
  target: HTMLCanvasElement,
  loaded: LoadedClip,
  m: Motion,
  walkFrameIdx = 5
): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0) return false;
  const isWalk = loaded.id === 'walk' || loaded.id === 'trot';
  const safeWalkIdx = ((walkFrameIdx % WALK_FRAME_COUNT) + WALK_FRAME_COUNT) % WALK_FRAME_COUNT;
  const bodyImg = isWalk ? (getWalkFrameImage(safeWalkIdx) ?? loaded.body) : loaded.body;
  const bodyKey = isWalk ? WALK_FRAME_SRCS[safeWalkIdx] : loaded.clip.src;

  const g = getGl();
  if (!g || g.gl.isContextLost()) {
    ctx.clearRect(0, 0, width, height);
    const liftPx = loaded.clip.liftY * height;
    if (loaded.back) ctx.drawImage(loaded.back, 0, liftPx, width, height);
    ctx.drawImage(bodyImg, 0, liftPx, width, height);
    return false;
  }

  const { gl, poseP, canvas } = g;
  const { at } = poseP;
  const { clip } = loaded;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  gl.viewport(0, 0, width, height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);

  gl.useProgram(poseP.program);
  // Disable mesh vertex attributes if they differ from poseALoc
  for (const loc of [g.meshPosLoc, g.meshUvALoc, g.meshUvBLoc]) {
    if (loc >= 0 && loc !== g.poseALoc) gl.disableVertexAttribArray(loc);
  }
  gl.bindBuffer(gl.ARRAY_BUFFER, g.triVbo);
  gl.enableVertexAttribArray(g.poseALoc);
  gl.vertexAttribPointer(g.poseALoc, 2, gl.FLOAT, false, 0, 0);

  gl.uniform1i(at('body'), 0);
  gl.uniform1i(at('lid'), 1);

  const put = (i: number, r: Rotor | undefined, degrees: number): void => {
    if (!r) {
      RP_BUF.set([0, 0, 9, 9], i * 4);
      RQ_BUF.set([1, 1, 0, 0], i * 4);
      return;
    }
    RP_BUF.set([r.pivot[0], r.pivot[1], r.center[0], r.center[1]], i * 4);
    RQ_BUF.set([r.radius[0], r.radius[1], degrees * RAD, r.bend], i * 4);
  };
  put(0, clip.head, m.head);
  put(1, clip.ear, m.ear);
  put(2, clip.paw, m.paw);
  put(3, clip.tail, m.tailAmp);
  gl.uniform4fv(at('rp[0]'), RP_BUF);
  gl.uniform4fv(at('rq[0]'), RQ_BUF);
  gl.uniform4f(at('chest'), clip.chest[0], clip.chest[1], clip.chest[2], clip.chest[3]);
  gl.uniform1f(at('breath'), m.breath);
  gl.uniform1f(at('blink'), m.blink);
  gl.uniform1f(at('liftY'), clip.liftY);
  gl.uniform1f(at('trot'), loaded.id === 'trot' ? 1 : 0);
  gl.uniform1f(at('tailDroop'), m.tailDroop * RAD);
  gl.uniform1f(at('noBottomClip'), clip.noBottomClip ? 1 : 0);
  gl.uniform3f(at('pose'), m.rotate * RAD, m.shiftX, m.shiftY);
  gl.uniform2f(at('scale'), m.scaleX, m.scaleY);

  EYE_BUF.fill(0);
  clip.eyes.forEach((e, i) => {
    if (i < 2) EYE_BUF.set([e[0], e[1], e[2], e[3]], i * 4);
  });
  gl.uniform4fv(at('eye[0]'), EYE_BUF);
  gl.uniform2f(at('slope'), clip.eyes[0]?.[4] ?? 0, clip.eyes[1]?.[4] ?? 0);

  // Always bind a valid texture to unit 1 so sampler2D `lid` is complete on Safari 15 WebGL1.
  if (loaded.lid && clip.lid) {
    bindTexture(g, 1, clip.lid, loaded.lid, false);
  } else {
    bindTexture(g, 1, bodyKey, bodyImg, isWalk);
  }

  if (loaded.back && clip.back) {
    bindTexture(g, 0, clip.back, loaded.back, false);
    gl.uniform1f(at('hasLid'), 0);
    gl.uniform2f(at('wave'), m.tailPhase, 1);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    // Body layer of `stand` has no tail of its own.
    RQ_BUF[14] = 0;
    gl.uniform4fv(at('rq[0]'), RQ_BUF);
  }

  bindTexture(g, 0, bodyKey, bodyImg, isWalk);
  gl.uniform1f(at('hasLid'), loaded.lid ? 1 : 0);
  gl.uniform2f(at('wave'), m.tailPhase, 0);
  gl.drawArrays(gl.TRIANGLES, 0, 3);

  ctx.clearRect(0, 0, width, height);
  ctx.drawImage(canvas, 0, 0);
  return true;
}

/**
 * Draw one 17-keypoint TPS mesh-morphed transition frame between `canvasA` and `canvasB`.
 * Returns false if WebGL is unavailable and a 2D crossfade fallback was used.
 */
export function drawMeshMorph(
  target: HTMLCanvasElement,
  canvasA: HTMLCanvasElement,
  kA: readonly Keypoint[],
  canvasB: HTMLCanvasElement,
  kB: readonly Keypoint[],
  kCur: readonly Keypoint[],
  blend: number,
  opts: {
    reduced?: boolean;
    lambda?: number;
    tightOuter?: boolean;
    noBottomClip?: boolean;
    snapAVersion?: number;
    snapBVersion?: number;
  } = {}
): boolean {
  const ctx = target.getContext('2d');
  if (!ctx) return false;
  const { width, height } = target;
  if (width <= 0 || height <= 0 || canvasA.width <= 0 || canvasA.height <= 0 || canvasB.width <= 0 || canvasB.height <= 0) {
    return false;
  }
  const g = getGl();
  if (!g || g.gl.isContextLost()) {
    ctx.clearRect(0, 0, width, height);
    ctx.globalAlpha = 1 - blend;
    ctx.drawImage(canvasA, 0, 0, width, height);
    ctx.globalAlpha = blend;
    ctx.drawImage(canvasB, 0, 0, width, height);
    ctx.globalAlpha = 1;
    return false;
  }

  const { gl, meshP, canvas } = g;
  const { at } = meshP;
  if (canvas.width !== width || canvas.height !== height) {
    canvas.width = width;
    canvas.height = height;
  }
  gl.viewport(0, 0, width, height);
  gl.clearColor(0, 0, 0, 0);
  gl.clear(gl.COLOR_BUFFER_BIT);

  gl.useProgram(meshP.program);

  if (opts.reduced) {
    fillIdentityMeshBuffer(MESH_BUF);
  } else {
    buildMorphMeshBuffer(MESH_BUF, kCur, kA, kB, opts.lambda ?? 0.0012);
  }

  if (
    g.poseALoc >= 0 &&
    g.poseALoc !== g.meshPosLoc &&
    g.poseALoc !== g.meshUvALoc &&
    g.poseALoc !== g.meshUvBLoc
  ) {
    gl.disableVertexAttribArray(g.poseALoc);
  }

  gl.bindBuffer(gl.ARRAY_BUFFER, g.meshVbo);
  gl.bufferData(gl.ARRAY_BUFFER, MESH_BUF, gl.DYNAMIC_DRAW);
  gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, g.meshIbo);

  gl.enableVertexAttribArray(g.meshPosLoc);
  gl.enableVertexAttribArray(g.meshUvALoc);
  gl.enableVertexAttribArray(g.meshUvBLoc);
  gl.vertexAttribPointer(g.meshPosLoc, 2, gl.FLOAT, false, 24, 0);
  gl.vertexAttribPointer(g.meshUvALoc, 2, gl.FLOAT, false, 24, 8);
  gl.vertexAttribPointer(g.meshUvBLoc, 2, gl.FLOAT, false, 24, 16);

  const verA = opts.snapAVersion;
  const needUploadA =
    verA === undefined ||
    g.lastDynA !== canvasA ||
    g.lastDynAVer !== verA ||
    g.lastDynAW !== canvasA.width ||
    g.lastDynAH !== canvasA.height;
  gl.activeTexture(gl.TEXTURE0);
  gl.bindTexture(gl.TEXTURE_2D, g.dynTexA);
  if (needUploadA) {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvasA);
    g.lastDynA = canvasA;
    g.lastDynAVer = verA ?? -1;
    g.lastDynAW = canvasA.width;
    g.lastDynAH = canvasA.height;
  }

  const verB = opts.snapBVersion;
  const needUploadB =
    verB === undefined ||
    g.lastDynB !== canvasB ||
    g.lastDynBVer !== verB ||
    g.lastDynBW !== canvasB.width ||
    g.lastDynBH !== canvasB.height;
  gl.activeTexture(gl.TEXTURE1);
  gl.bindTexture(gl.TEXTURE_2D, g.dynTexB);
  if (needUploadB) {
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, canvasB);
    g.lastDynB = canvasB;
    g.lastDynBVer = verB ?? -1;
    g.lastDynBW = canvasB.width;
    g.lastDynBH = canvasB.height;
  }

  gl.uniform1i(at('texA'), 0);
  gl.uniform1i(at('texB'), 1);
  gl.uniform1f(at('blend'), blend);
  gl.uniform1f(at('useTightOuter'), opts.tightOuter ? 1 : 0);
  gl.uniform1f(at('noBottomClip'), opts.noBottomClip ? 1 : 0);

  gl.drawElements(gl.TRIANGLES, MESH_GRID_INDICES.length, gl.UNSIGNED_SHORT, 0);

  ctx.clearRect(0, 0, width, height);
  ctx.drawImage(canvas, 0, 0);
  return true;
}
