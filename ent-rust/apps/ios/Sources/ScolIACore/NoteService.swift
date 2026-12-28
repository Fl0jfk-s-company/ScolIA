import Foundation

// Note de service aux personnels (lot AN10), miroir de `NoteService.kt` : brouillon, aperçu, publication confirmée.
// Le serveur juge le droit `annonces.publier`, calcule les destinataires et refuse un aperçu périmé.

public struct CritereAudience: Encodable, Equatable, Sendable {
    public let sens: String
    public let type: String
    public init(sens: String = "inclure", type: String) { self.sens = sens; self.type = type }
}

public struct NouvelleNote: Encodable, Equatable, Sendable {
    public let nature = "note_service"
    public let titre: String
    public let corps: String
    public let publicVise = "personnels"
    public let importance = "normale"
    public let criteres: [CritereAudience]
}

public struct ModificationNote: Encodable, Equatable, Sendable {
    public let titre: String
    public let corps: String
    public let criteres: [CritereAudience]
}

/// Ce que l'appli lit d'une publication ; le reste est ignoré.
public struct BrouillonNote: Decodable, Equatable, Sendable {
    public let id: String
    public let statut: String?
}

public struct ApercuNote: Decodable, Equatable, Sendable {
    public let nbDestinataires: Int
    public let empreinte: String
}

public struct ConfirmationNote: Encodable, Equatable, Sendable {
    public let empreinte: String
    public let nbDestinataires: Int
}

public extension Module {
    static let noteService = Module(id: "noteService", titre: "Note de service", ordre: 113, symbole: "square.and.pencil")
}

public enum NoteService {
    public static let titreMax = 120
    public static let corpsMax = 8000
    public static let chemin = "/publications"
    public static let tous = "etablissement"

    /// Viser des personnels demande le droit à la portée de l'établissement.
    public static let declaration = DeclarationModule(.noteService) { c in
        c.profil == .personnel && c.aEtablissement("annonces.publier")
    }

    public static let publics: [(type: String, libelle: String)] = [
        (tous, "Tous les personnels"),
        ("enseignants", "Enseignants"),
        ("vie_scolaire", "Vie scolaire"),
        ("administratifs", "Administratifs"),
        ("direction", "Direction"),
        ("sante", "Santé"),
        ("autres_personnels", "Autres personnels"),
    ]

    /// « Tous les personnels » remplace les autres choix.
    public static func basculer(_ choix: Set<String>, _ type: String) -> Set<String> {
        if choix.contains(type) { return choix.subtracting([type]) }
        if type == tous { return [tous] }
        return choix.subtracting([tous]).union([type])
    }

    /// Ordre stable, sans doublon.
    public static func criteres(_ choix: Set<String>) -> [CritereAudience] {
        publics.map(\.type).filter { choix.contains($0) }.map { CritereAudience(type: $0) }
    }

    private static func net(_ s: String) -> String { s.trimmingCharacters(in: .whitespacesAndNewlines) }

    public static func erreur(titre: String, corps: String, choix: Set<String>) -> String? {
        if net(titre).isEmpty { return "Saisissez un titre." }
        if net(titre).unicodeScalars.count > titreMax { return "Le titre dépasse \(titreMax) caractères." }
        if net(corps).isEmpty { return "Saisissez le texte de la note." }
        if net(corps).unicodeScalars.count > corpsMax { return "Le texte dépasse \(corpsMax) caractères." }
        if criteres(choix).isEmpty { return "Choisissez au moins un public." }
        return nil
    }

    public static func resume(_ a: ApercuNote) -> String {
        switch a.nbDestinataires {
        case 0: return "Aucun destinataire : changez le public."
        case 1: return "1 destinataire"
        default: return "\(a.nbDestinataires) destinataires"
        }
    }

    public static func intention(_ brouillon: String?, titre: String, corps: String, choix: Set<String>) -> String {
        "note:\(brouillon ?? "-"):\(criteres(choix).map(\.type).joined(separator: ","))\u{1F}\(net(titre))\u{1F}\(net(corps))"
    }

    static func nettoyer(_ s: String) -> String { net(s) }
}

public extension ApiClient {
    /// `POST /publications` : crée le brouillon ; rien n'est diffusé.
    func creerNoteService(titre: String, corps: String, choix: Set<String>, cle: String? = nil) async throws -> BrouillonNote {
        let n = NouvelleNote(titre: NoteService.nettoyer(titre), corps: NoteService.nettoyer(corps), criteres: NoteService.criteres(choix))
        return try decoder(try await envoyer("POST", NoteService.chemin, corps: try Self.encodeur.encode(n), cle: cle))
    }

    /// `PUT /publications/{id}` : reprend le brouillon après un aperçu.
    func modifierNoteService(_ id: String, titre: String, corps: String, choix: Set<String>, cle: String? = nil) async throws -> BrouillonNote {
        let n = ModificationNote(titre: NoteService.nettoyer(titre), corps: NoteService.nettoyer(corps), criteres: NoteService.criteres(choix))
        return try decoder(try await envoyer("PUT", "\(NoteService.chemin)/\(seg(id))", corps: try Self.encodeur.encode(n), cle: cle))
    }

    func apercuNoteService(_ id: String) async throws -> ApercuNote {
        try decoder(try await envoyer("POST", "\(NoteService.chemin)/\(seg(id))/apercu", corps: Data("{}".utf8)))
    }

    /// Publication : uniquement après confirmation explicite, avec les chiffres de l'aperçu affiché.
    func publierNoteService(_ id: String, _ a: ApercuNote, cle: String? = nil) async throws -> BrouillonNote {
        let c = ConfirmationNote(empreinte: a.empreinte, nbDestinataires: a.nbDestinataires)
        return try decoder(try await envoyer("POST", "\(NoteService.chemin)/\(seg(id))/publier", corps: try Self.encodeur.encode(c), cle: cle))
    }
}
