// The only boundary with the running application is the board's wires. Keep
// pin assignments, touch registers and panel format out of the browser UI.
const side = 466;
const cw = 20,
    ccw = 21,
    touchIrq = 26,
    powerPin = 2;

class Touch {
    connected = true;
    register = 0;
    contact = null;
    unread = false;
    reads = 0;

    transfer({ write, readLen }) {
        // The CST9217 driver writes a big-endian register address, then reads
        // in a separate transaction. The initial address probe has no payload.
        if (write.length >= 2) this.register = write[0] * 256 + write[1];
        const bytes = new Uint8Array(readLen);
        if (!readLen) return bytes;
        switch (this.register) {
            case 0xd1f8:
                bytes.set([side & 255, side >> 8, side & 255, side >> 8]);
                break;
            case 0xd204:
                bytes.set([0, 0, 0x17, 0x92]);
                break;
            case 0xd000:
                ++this.reads;
                this.unread = false;
                bytes[6] = 0xab;
                if (this.contact) {
                    // Board Manager enables both mirrors. Undo the driver's x_max - x.
                    const x = side - this.contact.x,
                        y = side - this.contact.y;
                    bytes.set([6, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 50, 1]);
                }
        }
        return bytes;
    }
}

export class PuckBoard {
    constructor(chip, protocol, unpackFrame, uartPeer, extraI2c = []) {
        this.extraI2c = extraI2c;
        this.uartPeer = uartPeer;
        this.chip = chip;
        this.protocol = protocol;
        this.unpackFrame = unpackFrame;
        this.attach();
    }

    restart() {
        // ESP-EMU retains flash. Drop old touch reports and direction pulses.
        this.chip.restart();
        this.attach();
    }

    powerCycle() {
        // Pulse CHIP_PU. The next restart now uses the power-on reset path,
        // instead of the software reset cause used by the Restart button.
        this.chip.set_en(false);
        this.chip.run_batch(80000);
        this.chip.set_en(true);
        this.chip.run_batch(80000);
        if (!this.chip.needs_restart()) throw Error("P4 did not reset on EN release");
        this.restart();
    }

    attach() {
        const { chip, protocol } = this;
        this.touch = new Touch();
        this.devices = new Map([...this.extraI2c, [0x5a, this.touch]]);
        const sensors = Array.from(this.devices.keys(), (addr) => ({ i2c: { addr, sclPin: 8, sdaPin: 7 } }));
        this.pixels = new Uint8Array(side * side * 2);
        this.frames = this.pulses = 0;
        this.lastFrame = undefined;
        this.ready = false;
        this.serial = "";
        this.uartPeer?.reset();
        this.queue = [];
        this.pin = this.releaseAt = this.nextAt = 0;
        chip.cosim_attach(1000);
        this.send({
            register: {
                name: "puck",
                protoVersion: protocol.ProtoVersion.PROTO_VERSION_CURRENT,
                claims: [...sensors, { dsi: { virtualChannel: 0 } }],
            },
        });
        for (const pin of [cw, ccw, touchIrq, powerPin]) chip.gpio_set_input(pin, true);
        this.drain();
    }

    send(message) {
        this.chip.cosim_push_inbound("puck", this.protocol.EmulatorMessage.encode(message).finish());
        this.chip.cosim_service();
    }

    drain() {
        for (;;) {
            const frame = this.chip.cosim_take_outbound();
            if (!frame?.length) return;
            const message = this.protocol.EmulatorMessage.decode(this.unpackFrame(frame).payload);
            const { registerAck, busRequest, dsiEvent } = message;
            if (registerAck && !registerAck.accepted) throw new Error(registerAck.rejectReason);
            if (busRequest) {
                const device = this.devices.get(busRequest.i2c.addr);
                const connected = device?.connected ?? false;
                this.send({
                    busReply: {
                        correlationId: busRequest.correlationId,
                        op: this.protocol.BusOp.BUS_OP_I2C,
                        ack: connected,
                        data: connected ? device.transfer(busRequest.i2c) : undefined,
                    },
                });
            }
            if (dsiEvent) this.scan(dsiEvent);
        }
    }

    scan({ format, rows }) {
        if (
            format?.streaming &&
            (format.width !== side ||
                format.height !== side ||
                format.format !== this.protocol.DpiPixelFormat.DPI_PIXEL_FORMAT_RGB565_LE)
        )
            throw new Error("Expected a 466 x 466 RGB565 panel");
        if (!rows) return;
        // ESP-EMU can omit unchanged bands. Keep the other scan lines intact.
        this.pixels.set(rows.pixels, rows.y * side * 2);
        if (this.lastFrame !== Number(rows.frame)) {
            ++this.frames;
            this.lastFrame = Number(rows.frame);
        }
        // Panel startup produces solid black and white clears before the first
        // drawn frame. A non-uniform RGB565 band marks the first visible UI.
        if (!this.ready && rows.pixels.some((value, i) => value !== rows.pixels[i & 1])) this.ready = true;
    }

    pointer(point) {
        this.queue.push({ pin: touchIrq, point });
    }

    // A momentary active-low PWR press is independent of EN and the knob.
    powerKey() {
        this.queue.push({ pin: powerPin });
    }

    turn(steps) {
        for (let i = 0; i < Math.abs(steps); ++i) this.queue.push({ pin: steps > 0 ? cw : ccw });
    }

    // A display refresh can outlast the nominal 50 ms between touch reports.
    // Keep each press or release latched until the driver reads register 0xd000.
    input(now) {
        if (this.pin && now >= this.releaseAt) {
            this.chip.gpio_set_input(this.pin, true);
            this.pin = 0;
        }
        if (!this.queue.length || now < this.nextAt) return;
        if (this.queue[0].pin === touchIrq && this.touch.unread) return;
        const { pin, point } = this.queue.shift();
        if (pin === touchIrq) {
            this.touch.contact = point;
            this.touch.unread = true;
        } else if (pin !== powerPin) ++this.pulses;
        this.pin = pin;
        this.chip.gpio_set_input(pin, false);
        this.releaseAt = now + (pin === powerPin ? 80000 : 6000);
        this.nextAt = pin === powerPin ? this.releaseAt + 20000 : now + (pin === touchIrq ? 50000 : 20000);
    }

    advance(ms) {
        const chip = this.chip;
        const until = chip.emulated_us() + ms * 1000;
        const deadline = performance.now() + 5000;
        while (chip.emulated_us() < until) {
            this.input(chip.emulated_us());
            const output = chip.run_batch(80000);
            if (output) this.serial += this.uartPeer ? this.uartPeer.receive(output) : output;
            this.drain();
            if (this.allowRestart && chip.needs_restart() && !chip.faulted()) {
                // The P4 requested a reset. Preserve the flash, ROM path and boot log.
                const log = this.serial;
                this.restart();
                this.serial = log + "\nOTA reset\n";
                return;
            }
            if (chip.faulted() || chip.needs_restart() || performance.now() > deadline)
                throw new Error("P4 stopped responding. Check the serial log.");
        }
    }
}
