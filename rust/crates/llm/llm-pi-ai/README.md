# pi-ai adapter

English | [中文](README.zh.md)

## Request image size

The adapter downsizes images for model requests without stretching them or changing the stored attachments. `requestImageMaxDimension` sets both edge limits for a provider profile. Without it, the adapter uses the model catalog's `maxWidth` and `maxHeight` where present and defaults each missing edge limit to 2,000 pixels. Explicit limits may exceed the default. The pixel budget and encoded-byte limits still apply.
