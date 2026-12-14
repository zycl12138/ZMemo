const MAX_STICKER_DIMENSION = 128;
const MAX_PNG_DATAURL_LENGTH = 72_000;

/**
 * Downscales a user-picked/dropped image file to max 128x128 on an offscreen canvas
 * and returns a compact data URL suitable for local SQLite settings persistence.
 */
export async function compressStickerFile(file: File): Promise<string> {
  if (!file.type.startsWith('image/')) {
    throw new Error('请选择图片文件（PNG / JPG / GIF / WebP）');
  }

  const objectUrl = URL.createObjectURL(file);
  try {
    const img = await loadImage(objectUrl);
    const scale = Math.min(1, MAX_STICKER_DIMENSION / Math.max(img.width, img.height, 1));
    const width = Math.max(1, Math.round(img.width * scale));
    const height = Math.max(1, Math.round(img.height * scale));

    const canvas = document.createElement('canvas');
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext('2d');
    if (!ctx) {
      throw new Error('无法初始化图片画布');
    }
    ctx.imageSmoothingEnabled = true;
    ctx.imageSmoothingQuality = 'high';
    ctx.clearRect(0, 0, width, height);
    ctx.drawImage(img, 0, 0, width, height);

    // Keep PNG transparency by default (Safari 15 compatible)
    const pngUrl = canvas.toDataURL('image/png');
    if (pngUrl.length <= MAX_PNG_DATAURL_LENGTH) {
      return pngUrl;
    }

    // Fallback to JPEG if a complex photo exceeds compact budget
    return canvas.toDataURL('image/jpeg', 0.82);
  } finally {
    URL.revokeObjectURL(objectUrl);
  }
}

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error('图片读取失败'));
    img.src = src;
  });
}
