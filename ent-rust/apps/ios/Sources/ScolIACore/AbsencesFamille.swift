import Foundation

// MARK: Famille (12/AS2, AS3) : annoncer une absence et joindre une pièce
// Miroir de `AbsencesFamille.kt`. Le serveur décide de tout (lien parent, majorité, motif, période, doublon, pièce).

public struct DeclarationFamilleBody: Codable, Equatable, Sendable {
    public let eleveId: String
    public let debutJour: String
    public let finJour: String
    public let motif: String
    public let commentaire: String?
}

public struct EpisodeFamille: Codable, Equatable, Identifiable, Sendable {
    public let id: String
    public let jourDebut: String
    public let jourFin: String
    public let aJustifier: Bool
    public let libelle: String
    public init(id: String, jourDebut: String, jourFin: String, aJustifier: Bool, libelle: String = "") {
        self.id = id; self.jourDebut = jourDebut; self.jourFin = jourFin; self.aJustifier = aJustifier; self.libelle = libelle
    }
}

public struct FichierPiece: Codable, Equatable, Sendable {
    public let nom: String
    public let mimeType: String
    public let contenuBase64: String
    public init(nom: String, mimeType: String, contenuBase64: String) {
        self.nom = nom; self.mimeType = mimeType; self.contenuBase64 = contenuBase64
    }
}

public struct PieceBody: Codable, Equatable, Sendable {
    public let fichier: FichierPiece
}

public struct JustificatifRecu: Codable, Equatable, Sendable {
    public let id: String
}

public enum AbsencesFamille {
    public static let octetsMax = 8 * 1024 * 1024

    private static func nettoye(_ t: String) -> String { t.trimmingCharacters(in: .whitespacesAndNewlines) }
    private static func jourValide(_ t: String) -> Bool { t.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) != nil }

    /// Message d'erreur de la saisie ; `nil` si elle peut partir. Dates `AAAA-MM-JJ`, dernier jour vide = un seul jour.
    public static func erreur(debutJour: String, finJour: String, motif: String, commentaire: String) -> String? {
        let d = nettoye(debutJour)
        let f = nettoye(finJour).isEmpty ? d : nettoye(finJour)
        if motif.isEmpty { return "Choisissez un motif." }
        if !jourValide(d) || !jourValide(f) { return "Date invalide (AAAA-MM-JJ)." }
        if f < d { return "Le dernier jour ne peut pas précéder le premier." }
        if commentaire.count > AppelParent.commentaireMax { return "Le commentaire est limité à \(AppelParent.commentaireMax) caractères." }
        return nil
    }

    public static func corps(eleveId: String, debutJour: String, finJour: String, motif: String, commentaire: String) -> DeclarationFamilleBody? {
        guard erreur(debutJour: debutJour, finJour: finJour, motif: motif, commentaire: commentaire) == nil else { return nil }
        let d = nettoye(debutJour)
        let f = nettoye(finJour).isEmpty ? d : nettoye(finJour)
        let c = nettoye(commentaire)
        return DeclarationFamilleBody(eleveId: eleveId, debutJour: d, finJour: f, motif: motif, commentaire: c.isEmpty ? nil : c)
    }

    public static func intention(_ b: DeclarationFamilleBody) -> String {
        "absence-famille:\(b.eleveId):\(b.debutJour):\(b.finJour):\(b.motif)"
    }

    /// Épisodes auxquels une pièce peut encore être jointe.
    public static func aCompleter(_ l: [EpisodeFamille]) -> [EpisodeFamille] { l.filter { $0.aJustifier } }
}

public extension ApiClient {
    func declarerAbsenceFamille(_ corps: DeclarationFamilleBody, cle: String? = nil) async throws -> DeclarationEnregistree {
        try decoder(try await envoyer("POST", "/vs/declarations/famille", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func episodesFamille(_ eleveId: String) async throws -> [EpisodeFamille] {
        try await get("/assiduite/eleves/\(seg(eleveId))/episodes")
    }

    func joindrePiece(_ episodeId: String, fichier: FichierPiece, cle: String? = nil) async throws -> JustificatifRecu {
        try decoder(try await envoyer("POST", "/assiduite/episodes/\(seg(episodeId))/justificatifs",
                                      corps: try Self.encodeur.encode(PieceBody(fichier: fichier)), cle: cle))
    }
}
