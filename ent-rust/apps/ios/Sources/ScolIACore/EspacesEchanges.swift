import Foundation

// Espaces : recherche, commentaires, signalement, casier et portfolio (socle 32), miroir de `EspacesEchanges.kt`.
// La modération, la remise aux élèves et l'administration restent sur le web. Rien en cache hors ligne.

public struct ResultatEspace: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let dossier: Bool
    public let espaceId: String
    public let espaceLibelle: String
    public let dossierParentId: String?
    public let nom: String

    enum CodingKeys: String, CodingKey {
        case id, dossier, nom
        case espaceId = "espace_id", espaceLibelle = "espace_libelle", dossierParentId = "dossier_parent_id"
    }
}

public struct CommentaireEspace: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let parentId: String?
    public let auteurNom: String
    /// Absent : masqué ou retiré, et je ne peux pas le lire.
    public let texte: String?
    public let etat: String
    public let aMoi: Bool

    enum CodingKeys: String, CodingKey { case id, texte, etat; case parentId = "parent_id", auteurNom = "auteur_nom", aMoi = "a_moi" }
}

public struct FilCommentaires: Decodable, Sendable, Equatable {
    public let ouverts: Bool
    public let peutCommenter: Bool
    public let commentaires: [CommentaireEspace]

    enum CodingKeys: String, CodingKey { case ouverts, commentaires; case peutCommenter = "peut_commenter" }
}

public struct RemiseRecue: Decodable, Identifiable, Sendable, Equatable {
    public let remiseId: String
    public let nom: String
    public let consigne: String?
    public let deNom: String
    public let ouvert: Bool
    public let retire: Bool
    public var id: String { remiseId }

    enum CodingKeys: String, CodingKey { case nom, consigne, ouvert, retire; case remiseId = "remise_id", deNom = "de_nom" }
}

public struct TravailPortfolio: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let titre: String
    public let matiere: String?
    public let reflexion: String?
    public let visibilite: String
}

public struct PropositionPortfolio: Decodable, Identifiable, Sendable, Equatable {
    public let id: String
    public let nom: String
    public let deNom: String
    public let message: String?

    enum CodingKeys: String, CodingKey { case id, nom, message; case deNom = "de_nom" }
}

public struct Portfolio: Decodable, Sendable, Equatable {
    public let elements: [TravailPortfolio]
    public let propositions: [PropositionPortfolio]
}

private struct LienCourt: Decodable { let url: String }

public enum Echanges {
    public static let motifs: [(String, String)] = [
        ("blessant", "Propos blessants"),
        ("donnees_personnelles", "Image ou données d'une personne"),
        ("illicite", "Contenu illicite"),
        ("autre", "Autre"),
    ]

    public static let visibilites: [(String, String)] = [
        ("moi", "Moi seulement"),
        ("mes_professeurs", "Mes professeurs"),
        ("famille", "Ma famille et mes professeurs"),
    ]

    /// Chaque commentaire suivi de ses réponses.
    public static func ordonner(_ liste: [CommentaireEspace]) -> [CommentaireEspace] {
        liste.filter { $0.parentId == nil }.flatMap { racine in [racine] + liste.filter { $0.parentId == racine.id } }
    }

    /// Ce qui s'affiche à la place d'un texte que je ne peux pas lire.
    public static func texte(_ c: CommentaireEspace) -> String {
        c.texte ?? (c.etat == "masque" ? "Masqué par l'animateur." : "Retiré par son auteur.")
    }
}

private func enfantQ(_ nom: String, _ enfant: String?) -> String { enfant.map { "?\(nom)=\(seg($0))" } ?? "" }

public extension ApiClient {
    func rechercherEspaces(_ recherche: String) async throws -> [ResultatEspace] {
        try await get("/espaces/recherche?q=\(q(recherche.trimmingCharacters(in: .whitespaces)))")
    }

    func commentairesEspace(_ elementId: String) async throws -> FilCommentaires {
        try await get("/espaces/elements/\(seg(elementId))/commentaires")
    }

    func commenterEspace(_ elementId: String, texte: String, parent: String?, cle: String? = nil) async throws {
        var corps = ["texte": texte]
        if let p = parent { corps["parent_id"] = p }
        _ = try await envoyer("POST", "/espaces/elements/\(seg(elementId))/commentaires",
                              corps: try JSONSerialization.data(withJSONObject: corps), cle: cle)
    }

    func retirerCommentaireEspace(_ commentaireId: String) async throws {
        _ = try await envoyer("POST", "/espaces/commentaires/\(seg(commentaireId))/retirer", corps: nil)
    }

    /// `cible` : `element` ou `commentaire`.
    func signalerEspace(_ cible: String, id: String, motif: String) async throws {
        let corps = ["cible_type": cible, "cible_id": id, "motif": motif]
        _ = try await envoyer("POST", "/espaces/signalements", corps: try JSONSerialization.data(withJSONObject: corps))
    }

    func casierRecu(_ enfant: String?) async throws -> [RemiseRecue] {
        try await get("/casier/recu\(enfantQ("enfant", enfant))")
    }

    /// Un lien court, suivi aussitôt.
    func octetsRemise(_ remiseId: String, enfant: String?) async throws -> Data {
        let brut = try await envoyer("POST", "/casier/recu/\(seg(remiseId))/lien\(enfantQ("enfant", enfant))", corps: nil)
        let lien = try JSONDecoder().decode(LienCourt.self, from: brut)
        return try await octetsSignes(lien.url)
    }

    func portfolio(_ eleve: String?) async throws -> Portfolio { try await get("/portfolio\(enfantQ("eleve", eleve))") }

    func octetsPortfolio(_ id: String, eleve: String?) async throws -> Data {
        let brut = try await envoyer("POST", "/portfolio/\(seg(id))/lien\(enfantQ("eleve", eleve))", corps: nil)
        let lien = try JSONDecoder().decode(LienCourt.self, from: brut)
        return try await octetsSignes(lien.url)
    }

    func verserAuPortfolio(_ elementId: String, titre: String) async throws {
        let corps = ["element_id": elementId, "titre": titre, "visibilite": "moi"]
        _ = try await envoyer("POST", "/portfolio", corps: try JSONSerialization.data(withJSONObject: corps))
    }

    func reglerPortfolio(_ t: TravailPortfolio, visibilite: String) async throws {
        var corps = ["titre": t.titre, "visibilite": visibilite]
        if let m = t.matiere { corps["matiere"] = m }
        if let r = t.reflexion { corps["reflexion"] = r }
        _ = try await envoyer("PUT", "/portfolio/\(seg(t.id))", corps: try JSONSerialization.data(withJSONObject: corps))
    }

    func retirerDuPortfolio(_ id: String) async throws {
        _ = try await envoyer("DELETE", "/portfolio/\(seg(id))", corps: nil)
    }

    func repondrePortfolio(_ propositionId: String, accepter: Bool) async throws {
        _ = try await envoyer("POST", "/portfolio/propositions/\(seg(propositionId))",
                              corps: try JSONSerialization.data(withJSONObject: ["accepter": accepter]))
    }
}

// MARK: - Module (registre)

extension Module {
    /// Ce qu'on m'a remis et mon portfolio (élève et famille).
    public static let casier = Module(id: "casier", titre: "Casier et portfolio", ordre: 145, symbole: "tray")
}

extension DeclarationModule {
    public static let casier = DeclarationModule(.casier) { $0.profil == .eleve || $0.profil == .famille }
}
