/* exported paintPanel */

function paintPanel(context, image, bytes) {
    const rgb = new Uint16Array(bytes.buffer);
    for (let i = 0; i < rgb.length; i++) {
        const color = rgb[i];
        image.data[i * 4] = ((color >> 11) * 255) / 31;
        image.data[i * 4 + 1] = (((color >> 5) & 63) * 255) / 63;
        image.data[i * 4 + 2] = ((color & 31) * 255) / 31;
        image.data[i * 4 + 3] = 255;
    }
    context.putImageData(image, 0, 0);
}
