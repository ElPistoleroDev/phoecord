// The built-in background effects and the animated picture, each a pixel shader over one triangle
// that covers the window. Compiled on the layer's own thread, once, when it is first shown.

cbuffer Now : register(b0) {
    float2 size;       // what is drawn, in pixels of it
    float time;        // seconds it has been moving
    float unit;        // pixels to a pixel at 100% zoom
    float4 base;       // the chat's background
    float4 deep;       // the bars' background
    float4 accent;
    float2 picture;    // the picture's size
    float cover;       // 1: fills the window, 0: shown whole
    float light;       // 1: a light theme
};

Texture2D shown : register(t0);
SamplerState smooth_edge : register(s0);

float4 vs(uint id : SV_VertexID) : SV_Position {
    return float4(id == 2 ? 3 : -1, id == 1 ? 3 : -1, 0, 1);
}

float hash(float2 p) {
    float3 q = frac(float3(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return frac((q.x + q.y) * q.z);
}

// Half a shade of noise: slow, wide gradients show bands without it.
float4 done(float3 colour, float2 at) {
    return float4(saturate(colour + (hash(at) - 0.5) / 255.0), 1);
}

float blob(float2 p, float2 middle, float wide) {
    float2 d = (p - middle) / wide;
    return exp(-dot(d, d));
}

// Three wide spots of the theme's colours that wander around.
float4 gradient(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy / size;
    float t = time * 0.12;
    float3 side = lerp(accent.rgb, accent.gbr, 0.45);
    float3 c = lerp(deep.rgb, base.rgb, p.y);
    c = lerp(c, accent.rgb, 0.55 * blob(p, float2(0.5 + 0.4 * sin(t), 0.4 + 0.35 * cos(t * 0.8)), 0.5));
    c = lerp(c, side, 0.45 * blob(p, float2(0.5 + 0.45 * cos(t * 0.7 + 2), 0.6 + 0.3 * sin(t * 1.1)), 0.45));
    c = lerp(c, deep.rgb, 0.6 * blob(p, float2(0.5 + 0.4 * sin(t * 0.6 + 4), 0.5 + 0.4 * cos(t + 1)), 0.4));
    return done(c, at.xy);
}

// Five soft waves, one behind the other, from the lower part of the window.
float4 waves(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy / size;
    float x = at.x / unit * 0.0045;
    float3 c = lerp(deep.rgb, base.rgb, p.y);
    [unroll] for (int i = 0; i < 5; i++) {
        float n = i;
        float t = time * (0.18 + 0.05 * n);
        float y = 0.42 + 0.12 * n
            + 0.050 * sin(x * (1.0 + 0.22 * n) + t + n * 1.7)
            + 0.025 * sin(x * (2.3 - 0.25 * n) - t * 1.3 + n * 4.1);
        float inside = smoothstep(0.0, 2.0 / size.y, p.y - y);
        float crest = exp(-max(p.y - y, 0.0) * 9.0);
        c = lerp(c, accent.rgb, inside * (0.06 + 0.16 * crest));
    }
    return done(c, at.xy);
}

// Stars in four depths that drift and twinkle; in a light theme they are of the accent.
float4 stars(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy / unit;
    float2 whole = size / unit;
    float3 c = lerp(deep.rgb, base.rgb, at.y / size.y);
    c = lerp(c, accent.rgb, 0.10 * blob(at.xy / size, float2(0.7, 0.35), 0.55));
    float3 star = lerp(float3(1, 1, 1), accent.rgb, light);
    [unroll] for (int i = 0; i < 4; i++) {
        float cell = 46.0 + 30.0 * i;
        float2 q = p + float2(time * (1.5 + 1.8 * i), time * (0.4 + 0.3 * i)) + 517.0 * i;
        float2 id = floor(q / cell);
        float2 in_cell = q - id * cell;
        float seed = hash(id + 19.0 * i);
        float2 middle = cell * (0.15 + 0.7 * float2(hash(id + 3.7), hash(id + 8.1)));
        float r = (0.55 + 0.28 * i) * (0.6 + 0.8 * seed);
        float d = length(in_cell - middle);
        float twinkle = 0.65 + 0.35 * sin(time * (0.5 + 1.4 * seed) + seed * 40.0);
        float on = step(0.35, seed);
        float glow = smoothstep(r + 0.7, r - 0.3, d) + 0.25 * exp(-d / (r * 2.2));
        c = lerp(c, star, saturate(on * twinkle * glow * (0.55 + 0.12 * i)));
    }
    return done(c, at.xy);
}

// Curtains of light over the upper half.
float4 aurora(float4 at : SV_Position) : SV_Target {
    float2 p = at.xy / size;
    float x = at.x / unit * 0.0022;
    float3 c = lerp(deep.rgb, base.rgb, p.y);
    float3 side = lerp(accent.rgb, accent.brg, 0.55);
    [unroll] for (int i = 0; i < 3; i++) {
        float n = i;
        float t = time * (0.07 + 0.02 * n);
        float bend = 0.10 * sin(x * 1.7 + t * 2.1 + n * 2.0) + 0.05 * sin(x * 4.1 - t * 3.3 + n);
        float foot = 0.42 + 0.12 * n + bend;
        float above = foot - p.y;
        float rays = 0.65 + 0.35 * sin(x * 21.0 + 3.0 * sin(x * 3.0 + t * 4.0) + t * 5.0 + n * 3.0);
        float curtain = smoothstep(-0.03, 0.05, above) * exp(-max(above, 0.0) * 4.5);
        c = lerp(c, lerp(accent.rgb, side, 0.5 * n), 0.38 * curtain * rays);
    }
    return done(c, at.xy);
}

// The animated picture over the base colour, which also fills the bars beside a whole one.
float4 movie(float4 at : SV_Position) : SV_Target {
    float2 fits = size / picture;
    float scale = cover > 0.5 ? max(fits.x, fits.y) : min(fits.x, fits.y);
    float2 uv = (at.xy - 0.5 * size) / (scale * picture) + 0.5;
    float2 in_it = step(0.0, uv) * step(uv, 1.0);
    float4 c = shown.SampleLevel(smooth_edge, uv, 0);
    return float4(lerp(base.rgb, c.rgb, c.a * in_it.x * in_it.y), 1);
}
