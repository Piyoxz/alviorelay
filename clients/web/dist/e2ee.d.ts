export interface EncryptedChatPayload {
    keyId: string;
    ivB64: string;
    ciphertextB64: string;
    senderPubKeyB64?: string;
}
export declare class AlvioE2eeManager {
    private roomKey;
    private keyId;
    private kidByte;
    private frameCounter;
    private identityKeyPair;
    isEnabled(): boolean;
    getKeyId(): string;
    clear(): void;
    setRoomPassphrase(roomId: string, passphrase: string): Promise<string>;
    generateIdentityKeyPair(): Promise<{
        publicKeyB64: string;
    }>;
    deriveSharedKey(remotePubKeyB64: string): Promise<CryptoKey>;
    encryptText(plaintext: string): Promise<EncryptedChatPayload>;
    decryptText(msg: EncryptedChatPayload): Promise<string>;
    encryptMediaFrame(frame: Uint8Array, counter?: number): Promise<Uint8Array>;
    decryptMediaFrame(encrypted: Uint8Array): Promise<Uint8Array>;
    attachToPeerConnection(pc: RTCPeerConnection | null): boolean;
}
//# sourceMappingURL=e2ee.d.ts.map