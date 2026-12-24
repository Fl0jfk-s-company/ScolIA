import Foundation

// MARK: - Appel : minutes de retard et correction après validation (mêmes routes que le web)
// Miroir de `CorrectionAppel.kt`. Sources : `ent-api/src/assiduite.rs` (`/appels/{id}/v2*`). Les droits et délais sont ceux du
// serveur : un intervenant corrige le jour même, la vie scolaire ensuite, chaque correction avec un motif et historisée.

/// Ligne lue avec sa version : une correction part de ce que la personne a sous les yeux.
public struct LigneAppelDetail: Codable, Equatable, Sendable {
    public let eleveId: String
    public let etat: String
    public var minutesRetard: Int? = nil
    public let version: Int
}

public struct AppelDetail: Codable, Equatable, Sendable {
    public var lignes: [LigneAppelDetail] = []
}

public struct PointerRetardBody: Encodable, Sendable {
    public let eleveId: String
    public let etat = "retard"
    public let minutes: Int
    public init(eleveId: String, minutes: Int) {
        self.eleveId = eleveId
        self.minutes = minutes
    }
}

public struct CorrectionLigneBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let etat: String
    public let minutes: Int?
    public let motifCode: String
    public let motifTexte: String?
    public let versionBase: Int
    public init(eleveId: String, etat: String, minutes: Int?, motifCode: String, motifTexte: String?, versionBase: Int) {
        self.eleveId = eleveId
        self.etat = etat
        self.minutes = minutes
        self.motifCode = motifCode
        self.motifTexte = motifTexte
        self.versionBase = versionBase
    }
}

public enum CorrectionAppel {
    /// Motifs proposés au professeur, dans l'ordre du web.
    public static let motifs: [(code: String, libelle: String)] = [
        ("erreur_saisie", "Erreur de saisie"),
        ("billet_entree", "Billet d'entrée à la vie scolaire"),
        ("oubli", "Oubli"),
    ]

    public static let ligneChangee = "Cette ligne a été corrigée par quelqu'un d'autre. Vérifiez, puis recommencez si besoin."

    /// Minutes de retard : entier de 1 à 600, sinon `nil`.
    public static func minutes(_ texte: String) -> Int? {
        guard let n = Int(texte.trimmingCharacters(in: .whitespaces)), (1...600).contains(n) else { return nil }
        return n
    }
}

extension ApiClient {
    public func appelDetail(_ appelId: String) async throws -> AppelDetail {
        try await get("/appels/\(seg(appelId))/v2")
    }

    @discardableResult
    public func pointerRetard(appelId: String, eleveId: String, minutes: Int, cle: String? = nil) async throws -> LigneAppelDetail {
        let corps = try Self.encodeur.encode(PointerRetardBody(eleveId: eleveId, minutes: minutes))
        return try decoder(try await envoyer("POST", "/appels/\(seg(appelId))/v2/lignes", corps: corps, cle: cle))
    }

    @discardableResult
    public func corrigerLigne(appelId: String, _ correction: CorrectionLigneBody) async throws -> LigneAppelDetail {
        let corps = try Self.encodeur.encode(correction)
        return try decoder(try await envoyer("POST", "/appels/\(seg(appelId))/v2/corrections", corps: corps, cle: nil))
    }
}
