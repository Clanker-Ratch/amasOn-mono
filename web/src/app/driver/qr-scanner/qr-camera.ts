import { InjectionToken } from '@angular/core';
import { QRCanvas, frameLoop, rearCamera } from 'qr/dom.js';

/**
 * Shows the rear camera in `video` and calls `onCode` with every QR code it
 * sees, also the same one again. Resolves to the function that closes it.
 */
export type OpenQrCamera = (
  video: HTMLVideoElement,
  onCode: (code: string) => void,
) => Promise<() => void>;

/** Replaced in the tests, which have no camera. */
export const OPEN_QR_CAMERA = new InjectionToken<OpenQrCamera>('OPEN_QR_CAMERA', {
  factory: () => openRearCamera,
});

const openRearCamera: OpenQrCamera = async (video, onCode) => {
  const camera = await rearCamera(video);
  const canvas = new QRCanvas();
  const stopReading = frameLoop(() => {
    void camera.readFrame(canvas, true).then((code) => {
      if (typeof code === 'string') onCode(code);
    });
  }, video);
  return () => {
    stopReading();
    camera.stop();
    canvas.clear();
  };
};
