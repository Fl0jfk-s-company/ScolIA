import Foundation

// Signature de documents et parapheur (socle 7, lots D6 et D13), miroir de `SignaturesDocuments.kt`.
// Sources : `ent-types/src/documents_signature.rs`, `ent-api/src/documents_signatures.rs`. Le serveur relit à chaque
// appel qui peut lire et signer ; l'appli ne décide rien. Le PDF à signer reste en mémoire.

public struct LigneASigner: Decodable, Equatable, Identifiable, Sendable {
    public var id: String { signataireId }
    public let signataireId: String
    public let circuitId: String
    public let documentId: String
    public let titre: String
    public let echeance: String?
    public let modes: [String]
    public let formuleDelegation: String?
}

/// Options WebAuthn en JSON opaque : clés explicites, décodées sans conversion.
public struct DefiPasskeyDocument: Decodable, Equatable, Sendable {
    public let defiId: String
    public let options: JSONValue
    enum CodingKeys: String, CodingKey { case defiId = "defi_id", options }
}

public struct DefiCodeDocument: Decodable, Equatable, Sendable {
    public let defiId: String
    public let canalMasque: String
}

public struct SignatureFaite: Decodable, Equatable, Sendable {
    public let circuitComplet: Bool
    public let avertissement: String?
}

public enum SignaturesDocuments {
    public static let mentionPapier = "Cette signature se fait au secrétariat ou sur papier."
    public static let motifTropCourt = "Dites pourquoi vous refusez (3 caractères au moins)."

    public static func parPasskey(_ l: LigneASigner) -> Bool { l.modes.contains("passkey") }
    public static func parCode(_ l: LigneASigner) -> Bool { l.modes.contains("code_sms") }
    /// Aucun mode en ligne : la signature se fait à l'établissement.
    public static func aLEtablissement(_ l: LigneASigner) -> Bool { !parPasskey(l) && !parCode(l) }

    public static func echeance(_ l: LigneASigner) -> String? {
        guard let p = l.echeance?.split(separator: "-"), p.count == 3 else { return nil }
        return "À signer avant le \(p[2])/\(p[1])/\(p[0])"
    }

    public static func message(_ f: SignatureFaite) -> String { f.avertissement ?? "Document signé." }
    public static func motifValide(_ m: String) -> Bool { m.trimmingCharacters(in: .whitespacesAndNewlines).count >= 3 }
}

public extension ApiClient {
    func documentsASigner() async throws -> [LigneASigner] { try await get("/signatures/a-signer") }
    func parapheur() async throws -> [LigneASigner] { try await get("/signatures/parapheur") }

    func lireDocumentASigner(_ signataireId: String) async throws -> Data {
        try await envoyer("GET", "/signatures/signataires/\(seg(signataireId))/document", corps: nil)
    }

    func defiSignature(_ signataireId: String) async throws -> DefiPasskeyDocument {
        try decoder(try await envoyer("POST", "/signatures/signataires/\(seg(signataireId))/defi", corps: nil), brut: true)
    }

    func signerParPasskey(defiId: String, credential: [String: Any]) async throws -> SignatureFaite {
        let corps = try JSONSerialization.data(withJSONObject: ["defi_id": defiId, "credential": credential])
        return try decoder(try await envoyer("POST", "/signatures/passkey", corps: corps))
    }

    func demanderCodeSignature(_ signataireId: String) async throws -> DefiCodeDocument {
        try decoder(try await envoyer("POST", "/signatures/signataires/\(seg(signataireId))/code", corps: nil))
    }

    func signerParCode(_ signataireId: String, defiId: String, code: String) async throws -> SignatureFaite {
        try await post("/signatures/signataires/\(seg(signataireId))/code/verification",
                       ["defi_id": defiId, "code": code.trimmingCharacters(in: .whitespaces)])
    }

    func refuserSignature(_ signataireId: String, motif: String) async throws {
        _ = try await envoyer("POST", "/signatures/signataires/\(seg(signataireId))/refus",
                              corps: try JSONSerialization.data(withJSONObject: ["motif": motif.trimmingCharacters(in: .whitespaces)]))
    }
}

// MARK: - Module (registre)

extension Module {
    public static let parapheur = Module(id: "parapheur", titre: "Parapheur", ordre: 206, symbole: "signature")
}

extension DeclarationModule {
    public static let parapheur = DeclarationModule(.parapheur) { $0.profil == .personnel && $0.aEtablissement("documents.signatures.gerer") }
}
