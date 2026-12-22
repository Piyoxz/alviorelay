export interface EncryptedChatPayload {
  keyId: string;
  ivB64: string;
  ciphertextB64: string;
  senderPubKeyB64?: string;
}

function getSubtle(): SubtleCrypto {
  const subtle = globalThis.crypto?.subtle;
  if (!subtle) {
    throw new Error('WebCrypto API (crypto.subtle) is not available in this runtime');
  }
  return subtle;
}

function bytesToBase64(bytes: Uint8Array): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i++) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function base64ToBytes(b64: string): Uint8Array {
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return copy.buffer;
}

function buildSframeIv(kid: number, counter: number): ArrayBuffer {
  const iv = new Uint8Array(12);
  iv[0] = kid & 0xff;
  const view = new DataView(iv.buffer);
  view.setUint32(8, counter >>> 0, false);
  return iv.buffer;
}

export class AlvioE2eeManager {
  private roomKey: CryptoKey | null = null;
  private keyId = '';
  private kidByte = 1;
  private frameCounter = 0;
  private identityKeyPair: CryptoKeyPair | null = null;

  public isEnabled(): boolean {
    return this.roomKey !== null;
  }

  public getKeyId(): string {
    return this.keyId;
  }

  public clear(): void {
    this.roomKey = null;
    this.keyId = '';
    this.frameCounter = 0;
  }

  public async setRoomPassphrase(roomId: string, passphrase: string): Promise<string> {
    const subtle = getSubtle();
    const enc = new TextEncoder();
    const passBytes = toArrayBuffer(enc.encode(passphrase));
    const saltBytes = toArrayBuffer(enc.encode(`alvio-e2ee-v1:${roomId}`));

    const baseKey = await subtle.importKey('raw', passBytes, 'PBKDF2', false, [
      'deriveKey',
    ]);
    const derived = await subtle.deriveKey(
      {
        name: 'PBKDF2',
        salt: saltBytes,
        iterations: 100_000,
        hash: 'SHA-256',
      },
      baseKey,
      { name: 'AES-GCM', length: 256 },
      false,
      ['encrypt', 'decrypt'],
    );

    const fpDigest = await subtle.digest(
      'SHA-256',
      toArrayBuffer(enc.encode(`fp:${roomId}:${passphrase}`)),
    );
    const fpBytes = new Uint8Array(fpDigest);
    this.keyId = Array.from(fpBytes.slice(0, 4))
      .map((b) => b.toString(16).padStart(2, '0'))
      .join('');
    this.kidByte = fpBytes[0] & 0x7f;
    this.roomKey = derived;
    this.frameCounter = 0;
    return this.keyId;
  }

  public async generateIdentityKeyPair(): Promise<{ publicKeyB64: string }> {
    const subtle = getSubtle();
    const kp = await subtle.generateKey(
      { name: 'ECDH', namedCurve: 'P-256' },
      true,
      ['deriveKey'],
    );
    this.identityKeyPair = kp;
    const spki = await subtle.exportKey('spki', kp.publicKey);
    return { publicKeyB64: bytesToBase64(new Uint8Array(spki)) };
  }

  public async deriveSharedKey(remotePubKeyB64: string): Promise<CryptoKey> {
    if (!this.identityKeyPair) {
      await this.generateIdentityKeyPair();
    }
    const subtle = getSubtle();
    const spki = toArrayBuffer(base64ToBytes(remotePubKeyB64));
    const remotePub = await subtle.importKey(
      'spki',
      spki,
      { name: 'ECDH', namedCurve: 'P-256' },
      false,
      [],
    );
    return subtle.deriveKey(
      { name: 'ECDH', public: remotePub },
      this.identityKeyPair!.privateKey,
      { name: 'AES-GCM', length: 256 },
      false,
      ['encrypt', 'decrypt'],
    );
  }

  public async encryptText(plaintext: string): Promise<EncryptedChatPayload> {
    if (!this.roomKey) {
      throw new Error('E2EE room key is not initialized');
    }
    const subtle = getSubtle();
    const iv = globalThis.crypto.getRandomValues(new Uint8Array(12));
    const encoded = toArrayBuffer(new TextEncoder().encode(plaintext));
    const cipher = await subtle.encrypt(
      { name: 'AES-GCM', iv: toArrayBuffer(iv) },
      this.roomKey,
      encoded,
    );
    return {
      keyId: this.keyId,
      ivB64: bytesToBase64(iv),
      ciphertextB64: bytesToBase64(new Uint8Array(cipher)),
    };
  }

  public async decryptText(msg: EncryptedChatPayload): Promise<string> {
    if (!this.roomKey) {
      throw new Error('E2EE room key is not initialized');
    }
    const subtle = getSubtle();
    const iv = toArrayBuffer(base64ToBytes(msg.ivB64));
    const cipher = toArrayBuffer(base64ToBytes(msg.ciphertextB64));
    const plain = await subtle.decrypt({ name: 'AES-GCM', iv }, this.roomKey, cipher);
    return new TextDecoder().decode(plain);
  }

  public async encryptMediaFrame(
    frame: Uint8Array,
    counter?: number,
  ): Promise<Uint8Array> {
    if (!this.roomKey) {
      throw new Error('E2EE room key is not initialized');
    }
    const subtle = getSubtle();
    const ctr = counter !== undefined ? counter >>> 0 : ++this.frameCounter >>> 0;
    const header = new Uint8Array(5);
    header[0] = this.kidByte;
    new DataView(header.buffer).setUint32(1, ctr, false);

    const encrypted = await subtle.encrypt(
      {
        name: 'AES-GCM',
        iv: buildSframeIv(this.kidByte, ctr),
        additionalData: toArrayBuffer(header),
      },
      this.roomKey,
      toArrayBuffer(frame),
    );

    const encBytes = new Uint8Array(encrypted);
    const out = new Uint8Array(5 + encBytes.byteLength);
    out.set(header, 0);
    out.set(encBytes, 5);
    return out;
  }

  public async decryptMediaFrame(encrypted: Uint8Array): Promise<Uint8Array> {
    if (!this.roomKey) {
      throw new Error('E2EE room key is not initialized');
    }
    if (encrypted.byteLength < 21) {
      throw new Error('Encrypted SFrame payload is too short');
    }
    const subtle = getSubtle();
    const header = encrypted.slice(0, 5);
    const kid = header[0];
    const ctr = new DataView(header.buffer, header.byteOffset, 5).getUint32(1, false);
    const body = encrypted.slice(5);

    const decrypted = await subtle.decrypt(
      {
        name: 'AES-GCM',
        iv: buildSframeIv(kid, ctr),
        additionalData: toArrayBuffer(header),
      },
      this.roomKey,
      toArrayBuffer(body),
    );
    return new Uint8Array(decrypted);
  }

  public attachToPeerConnection(pc: RTCPeerConnection | null): boolean {
    if (!pc || !this.roomKey) return false;
    let attached = false;

    for (const sender of pc.getSenders?.() || []) {
      const anySender = sender as any;
      if (typeof anySender.createEncodedStreams === 'function' && !anySender.__alvioE2eeAttached) {
        try {
          const { readable, writable } = anySender.createEncodedStreams();
          const transform = new TransformStream({
            transform: async (chunk: any, controller: any) => {
              if (!this.roomKey) {
                controller.enqueue(chunk);
                return;
              }
              try {
                const raw = new Uint8Array(chunk.data);
                const enc = await this.encryptMediaFrame(raw);
                chunk.data = toArrayBuffer(enc);
                controller.enqueue(chunk);
              } catch {
              }
            },
          });
          readable.pipeThrough(transform).pipeTo(writable).catch(() => {});
          anySender.__alvioE2eeAttached = true;
          attached = true;
        } catch {
        }
      }
    }

    for (const receiver of pc.getReceivers?.() || []) {
      const anyReceiver = receiver as any;
      if (
        typeof anyReceiver.createEncodedStreams === 'function' &&
        !anyReceiver.__alvioE2eeAttached
      ) {
        try {
          const { readable, writable } = anyReceiver.createEncodedStreams();
          const transform = new TransformStream({
            transform: async (chunk: any, controller: any) => {
              if (!this.roomKey) {
                controller.enqueue(chunk);
                return;
              }
              try {
                const enc = new Uint8Array(chunk.data);
                const plain = await this.decryptMediaFrame(enc);
                chunk.data = toArrayBuffer(plain);
                controller.enqueue(chunk);
              } catch {
              }
            },
          });
          readable.pipeThrough(transform).pipeTo(writable).catch(() => {});
          anyReceiver.__alvioE2eeAttached = true;
          attached = true;
        } catch {
        }
      }
    }

    return attached;
  }
}
