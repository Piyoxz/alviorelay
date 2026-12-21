export interface EncryptedChatPayload {
    keyId: string;
    ivB64: string;
    ciphertextB64: string;
    senderPubKeyB64?: string;
}
/**
 * Zero-knowledge End-to-End Encryption manager using native WebCrypto (AES-256-GCM + ECDH P-256).
 *
 * Covers both encrypted chat payloads and SFrame-style WebRTC encoded media frame protection
 * (`[1B kid][4B BE counter][AES-256-GCM ciphertext+tag]` with the 5-byte header authenticated as AAD).
 */
export declare class AlvioE2eeManager {
    private roomKey;
    private keyId;
    private kidByte;
    private frameCounter;
    private identityKeyPair;
    isEnabled(): boolean;
    getKeyId(): string;
    clear(): void;
    /**
     * Derives a room-scoped AES-256-GCM key using PBKDF2-SHA256 (100,000 iterations).
     */
    setRoomPassphrase(roomId: string, passphrase: string): Promise<string>;
    /**
     * Generates an ephemeral ECDH P-256 keypair and returns its base64-encoded SPKI public key.
     */
    generateIdentityKeyPair(): Promise<{
        publicKeyB64: string;
    }>;
    /**
     * Derives a pairwise AES-256-GCM shared key from a remote peer's base64 SPKI ECDH public key.
     */
    deriveSharedKey(remotePubKeyB64: string): Promise<CryptoKey>;
    encryptText(plaintext: string): Promise<EncryptedChatPayload>;
    decryptText(msg: EncryptedChatPayload): Promise<string>;
    /**
     * Encrypts an encoded RTP media frame in SFrame-style layout:
     * `[1B kid][4B BE counter][AES-256-GCM ciphertext+tag]` with the 5-byte header as AAD.
     */
    encryptMediaFrame(frame: Uint8Array, counter?: number): Promise<Uint8Array>;
    /**
     * Decrypts an SFrame-style encrypted RTP media frame and verifies header integrity (AAD).
     */
    decryptMediaFrame(encrypted: Uint8Array): Promise<Uint8Array>;
    /**
     * Hooks WebRTC Insertable Streams (`createEncodedStreams`) on senders/receivers when
     * supported by the browser so media frames leave the device already SFrame-encrypted.
     */
    attachToPeerConnection(pc: RTCPeerConnection | null): boolean;
}
//# sourceMappingURL=e2ee.d.ts.map