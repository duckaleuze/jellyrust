// Draws egui's meshes. These do the same as the OpenGL shaders in egui_glow.
//
// The program includes the compiled versions, so that it doesn't have to load
// Microsoft's shader compiler. After changing something here, run on Windows:
//   fxc /nologo /O3 /Qstrip_debug /Qstrip_reflect /T vs_4_0 /E vertex /Fo vertex.cso shaders.hlsl
//   fxc /nologo /O3 /Qstrip_debug /Qstrip_reflect /T ps_4_0 /E pixel /Fo pixel.cso shaders.hlsl

cbuffer Screen : register(b0) {
    float2 size_in_points;
};

Texture2D image : register(t0);
SamplerState smooth : register(s0);

struct Corner {
    float4 position : SV_Position;
    float4 color : COLOR;
    float2 uv : TEXCOORD;
};

Corner vertex(float2 position : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    Corner corner;
    corner.position = float4(2 * position.x / size_in_points.x - 1, 1 - 2 * position.y / size_in_points.y, 0, 1);
    corner.color = color;
    corner.uv = uv;
    return corner;
}

// Too little to see, but it hides the steps in soft gradients. From "Next Generation
// Post-Processing in Call of Duty: Advanced Warfare", Jimenez 2014.
float noise(float2 pixel) {
    return frac(52.9829189 * frac(0.06711056 * pixel.x + 0.00583715 * pixel.y));
}

float4 pixel(Corner corner) : SV_Target {
    // Colors are multiplied as they are, without converting them to linear light,
    // because that's the only way to get text to look right.
    float4 color = corner.color * image.Sample(smooth, corner.uv);
    color.rgb += (noise(corner.position.xy) - 0.5) * 0.95 / 255;
    return color;
}
