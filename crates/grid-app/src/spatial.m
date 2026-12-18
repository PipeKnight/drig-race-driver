#import <Foundation/Foundation.h>
#import <MetalFX/MetalFX.h>

// Both Bevy targets are sRGB. MetalFX perceptual mode consumes and produces
// display codes, so expose the same bytes through non-sRGB views. The UI
// samples the result through Bevy's original sRGB view.
void *drig_spatial_create(void *source, void *target) {
    @autoreleasepool {
        if (@available(macOS 13.0, *)) {
            id<MTLTexture> input = (__bridge id<MTLTexture>)source;
            id<MTLTexture> output = (__bridge id<MTLTexture>)target;
            if (![MTLFXSpatialScalerDescriptor supportsDevice:input.device] ||
                output.storageMode != MTLStorageModePrivate ||
                input.pixelFormat != MTLPixelFormatRGBA8Unorm_sRGB ||
                output.pixelFormat != MTLPixelFormatRGBA8Unorm_sRGB) {
                return NULL;
            }

            MTLFXSpatialScalerDescriptor *desc = [MTLFXSpatialScalerDescriptor new];
            desc.colorTextureFormat = MTLPixelFormatRGBA8Unorm;
            desc.outputTextureFormat = MTLPixelFormatRGBA8Unorm;
            desc.inputWidth = input.width;
            desc.inputHeight = input.height;
            desc.outputWidth = output.width;
            desc.outputHeight = output.height;
            desc.colorProcessingMode = MTLFXSpatialScalerColorProcessingModePerceptual;
            id<MTLFXSpatialScaler> scaler = [desc newSpatialScalerWithDevice:input.device];
            if (!scaler || (input.usage & scaler.colorTextureUsage) != scaler.colorTextureUsage ||
                (output.usage & scaler.outputTextureUsage) != scaler.outputTextureUsage) {
                return NULL;
            }
            scaler.colorTexture = [input newTextureViewWithPixelFormat:desc.colorTextureFormat];
            scaler.outputTexture = [output newTextureViewWithPixelFormat:desc.outputTextureFormat];
            if (!scaler.colorTexture || !scaler.outputTexture) {
                return NULL;
            }
            scaler.inputContentWidth = input.width;
            scaler.inputContentHeight = input.height;
            return (__bridge_retained void *)scaler;
        }
        return NULL;
    }
}

void drig_spatial_encode(void *handle, void *buffer) {
    @autoreleasepool {
        if (@available(macOS 13.0, *)) {
            id<MTLFXSpatialScaler> scaler = (__bridge id<MTLFXSpatialScaler>)handle;
            [scaler encodeToCommandBuffer:(__bridge id<MTLCommandBuffer>)buffer];
        }
    }
}

void drig_spatial_release(void *handle) {
    CFRelease(handle);
}

// Temporal consumes linear colour (hardware sRGB decode) and writes a linear
// floating-point image for the UI compositor. No exposure pass after tonemapping.
void *drig_temporal_create(void *source, void *target) {
    @autoreleasepool {
        if (@available(macOS 13.0, *)) {
            id<MTLTexture> input = (__bridge id<MTLTexture>)source;
            id<MTLTexture> output = (__bridge id<MTLTexture>)target;
            if (![MTLFXTemporalScalerDescriptor supportsDevice:input.device] ||
                output.storageMode != MTLStorageModePrivate ||
                (input.pixelFormat != MTLPixelFormatRGBA8Unorm_sRGB &&
                 input.pixelFormat != MTLPixelFormatRGBA16Float) ||
                output.pixelFormat != MTLPixelFormatRGBA16Float) {
                return NULL;
            }
            MTLFXTemporalScalerDescriptor *desc = [MTLFXTemporalScalerDescriptor new];
            desc.colorTextureFormat = input.pixelFormat;
            desc.outputTextureFormat = output.pixelFormat;
            desc.depthTextureFormat = MTLPixelFormatDepth32Float;
            desc.motionTextureFormat = MTLPixelFormatRG16Float;
            desc.inputWidth = input.width;
            desc.inputHeight = input.height;
            desc.outputWidth = output.width;
            desc.outputHeight = output.height;
            desc.autoExposureEnabled = NO;
            id<MTLFXTemporalScaler> scaler = [desc newTemporalScalerWithDevice:input.device];
            if (!scaler || (input.usage & scaler.colorTextureUsage) != scaler.colorTextureUsage ||
                (output.usage & scaler.outputTextureUsage) != scaler.outputTextureUsage) {
                return NULL;
            }
            scaler.colorTexture = input;
            scaler.outputTexture = output;
            scaler.inputContentWidth = input.width;
            scaler.inputContentHeight = input.height;
            // Bevy encodes current minus previous in UV units. MetalFX expects
            // the displacement back to the previous frame in input pixels.
            scaler.motionVectorScaleX = -(float)input.width;
            scaler.motionVectorScaleY = -(float)input.height;
            scaler.depthReversed = YES;
            return (__bridge_retained void *)scaler;
        }
        return NULL;
    }
}

bool drig_temporal_encode(void *handle, void *buffer, void *source, void *z, void *velocity,
                          float jitterX, float jitterY, bool reset) {
    @autoreleasepool {
        if (@available(macOS 13.0, *)) {
            id<MTLFXTemporalScaler> scaler = (__bridge id<MTLFXTemporalScaler>)handle;
            id<MTLTexture> colour = (__bridge id<MTLTexture>)source;
            if (colour.width != scaler.inputWidth || colour.height != scaler.inputHeight ||
                colour.pixelFormat != scaler.colorTextureFormat || colour.sampleCount != 1 ||
                (colour.usage & scaler.colorTextureUsage) != scaler.colorTextureUsage) {
                return false;
            }
            // Bevy can alternate its two scene attachments between frames.
            scaler.colorTexture = colour;
            id<MTLTexture> depth = (__bridge id<MTLTexture>)z;
            id<MTLTexture> motion = (__bridge id<MTLTexture>)velocity;
            if (depth.width != scaler.inputWidth || depth.height != scaler.inputHeight ||
                motion.width != scaler.inputWidth || motion.height != scaler.inputHeight ||
                depth.sampleCount != 1 || motion.sampleCount != 1 ||
                depth.pixelFormat != scaler.depthTextureFormat ||
                motion.pixelFormat != scaler.motionTextureFormat ||
                (depth.usage & scaler.depthTextureUsage) != scaler.depthTextureUsage ||
                (motion.usage & scaler.motionTextureUsage) != scaler.motionTextureUsage) {
                return false;
            }
            scaler.depthTexture = depth;
            scaler.motionTexture = motion;
            scaler.jitterOffsetX = jitterX;
            scaler.jitterOffsetY = jitterY;
            scaler.reset = reset;
            [scaler encodeToCommandBuffer:(__bridge id<MTLCommandBuffer>)buffer];
            return true;
        }
        return false;
    }
}
