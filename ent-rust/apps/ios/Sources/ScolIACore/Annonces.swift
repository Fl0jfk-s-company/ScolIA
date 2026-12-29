import Foundation

// Informations de l'établissement : lecture et accusé (socle 17, AN1a), miroir de `Annonces.kt`. Routes `GET /publications/fil`
// (ce qui a été adressé au compte) et `POST /publications/{id}/lue` (accusé, posé à l'ouverture explicite). Lecture seule hors
// accusé : rédiger et publier restent sur le web. Aucun cache hors ligne.

public struct PublicationFil: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nature: String?
    public let epinglee: Bool?
    public let importance: String?
    public let titre: String?
    public let chapeau: String?
    public let corps: String?
    public let publieeLe: String?
    public let lue: Bool?
    /// AN3 : prise de connaissance demandée par l'auteur, faite pour cette version, échéance (jour ISO).
    public let priseRequise: Bool?
    public let priseFaite: Bool?
    public let priseEcheance: String?
    /// ANN-175 : note de service parue pendant une absence de la personne.
    public var pendantAbsence: Bool? = nil
    public init(id: String, nature: String? = "annonce", epinglee: Bool? = false, importance: String? = "normale", titre: String? = "", chapeau: String? = nil, corps: String? = "", publieeLe: String? = nil, lue: Bool? = false, priseRequise: Bool? = false, priseFaite: Bool? = false, priseEcheance: String? = nil) {
        self.id = id; self.nature = nature; self.epinglee = epinglee; self.importance = importance; self.titre = titre
        self.chapeau = chapeau; self.corps = corps; self.publieeLe = publieeLe; self.lue = lue
        self.priseRequise = priseRequise; self.priseFaite = priseFaite; self.priseEcheance = priseEcheance
    }
}

public struct AccuseLecture: Decodable, Equatable, Sendable { public let lue: Bool? }

/// Réponse de `POST /publications/{id}/prise-de-connaissance` : version prise et horodatage du geste.
public struct PriseConnaissance: Decodable, Equatable, Sendable {
    public let version: Int?
    public let prisLe: String?
}

/// AN4 : ce qu'une campagne attend encore d'un enfant (`GET /publications/mes-attentes`). Aucune réponse, aucun montant.
public struct MonAttente: Decodable, Equatable, Sendable, Identifiable {
    public let publicationId: String
    public let attenteId: String
    public let typeAttente: String?
    public let libelle: String?
    public let echeance: String?
    public let eleveId: String?
    public let elevePrenom: String?
    public let etat: String?
    public var id: String { attenteId + (eleveId ?? "") }
}

/// Logique d'écran pure (testée hors iOS). Le serveur décide de l'audience ; l'appli affiche et pose l'accusé.
public enum Annonces {
    public static let cheminFil = "/publications/fil"
    public static let cheminMesAttentes = "/publications/mes-attentes"

    public static func attentesDe(_ l: [MonAttente], _ publication: String) -> [MonAttente] { l.filter { $0.publicationId == publication } }

    public static func libelleEtat(_ e: String?) -> String {
        switch e {
        case "fait": return "fait"
        case "en_cours": return "en contrôle"
        case "partiel": return "partiel"
        case "refuse": return "à refaire"
        case "non_facture": return "pas encore facturé"
        default: return "attendu"
        }
    }

    /// « Autorisation · Léa · attendu avant le 05/03/2026 ».
    public static func libelleAttente(_ a: MonAttente) -> String {
        var r = [a.libelle ?? ""]
        if let p = a.elevePrenom, !p.isEmpty { r.append(p) }
        var etat = libelleEtat(a.etat)
        if a.etat != "fait", let d = date(a.echeance) { etat += " avant le \(d)" }
        r.append(etat)
        return r.joined(separator: " · ")
    }

    /// Où répondre (le 17 ne porte aucune réponse).
    public static func ouRepondre(_ type: String?) -> String? {
        switch type {
        case "formulaire": return "Répondre dans « Formulaires »."
        case "document": return "Déposer la pièce dans « Mes documents »."
        case "creneau": return "Choisir un créneau dans « Rencontres »."
        case "paiement": return "Régler depuis vos factures."
        default: return nil
        }
    }

    public static func lue(_ id: String) -> String { "/publications/\(id)/lue" }

    public static func priseDeConnaissance(_ id: String) -> String { "/publications/\(id)/prise-de-connaissance" }

    /// Prise de connaissance demandée et pas encore faite pour cette version (une correction de fond la rend à refaire).
    public static func priseAFaire(_ p: PublicationFil) -> Bool { p.priseRequise == true && p.priseFaite != true }

    /// Ce que dit l'écran : à faire (avec l'échéance), faite, ou rien quand elle n'est pas demandée.
    public static func libellePrise(_ p: PublicationFil) -> String? {
        guard p.priseRequise == true else { return nil }
        if p.priseFaite == true { return "Prise de connaissance faite" }
        if let d = date(p.priseEcheance) { return "Prise de connaissance à faire avant le \(d)" }
        return "Prise de connaissance à faire"
    }

    public static func nonPrises(_ l: [PublicationFil]) -> Int { l.filter(priseAFaire).count }

    /// Épinglées d'abord, puis les plus récentes ; ordre stable (identifiant) à date égale.
    public static func ordonner(_ l: [PublicationFil]) -> [PublicationFil] {
        l.sorted { a, b in
            if (a.epinglee ?? false) != (b.epinglee ?? false) { return a.epinglee ?? false }
            let pa = a.publieeLe ?? "", pb = b.publieeLe ?? ""
            if pa != pb { return pa > pb }
            return a.id < b.id
        }
    }

    public static func nonLues(_ l: [PublicationFil]) -> Int { l.filter { $0.lue != true }.count }

    public static func resume(_ l: [PublicationFil]) -> String {
        switch nonLues(l) {
        case 0: return l.isEmpty ? "Aucune information pour le moment." : "Tout est lu."
        case 1: return "1 information non lue"
        case let n: return "\(n) informations non lues"
        }
    }

    public static func libelleNature(_ n: String?) -> String {
        switch n {
        case "actualite": return "Actualité"
        case "lettre": return "Lettre"
        case "campagne": return "Campagne"
        case "avis_organisation": return "Avis d'organisation"
        case "note_service": return "Note de service"
        case "representants": return "Représentants"
        case "partenaire": return "Partenaire"
        default: return "Annonce"
        }
    }

    public static func date(_ iso: String?) -> String? {
        let p = (iso ?? "").prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : nil
    }

    public static func detail(_ p: PublicationFil, avecEtat: Bool = true) -> String {
        var r: [String] = []
        if p.epinglee == true { r.append("épinglée") }
        if p.importance == "importante" { r.append("importante") }
        r.append(libelleNature(p.nature))
        if let d = date(p.publieeLe) { r.append(d) }
        if p.pendantAbsence == true { r.append("publiée pendant votre absence") }
        if avecEtat && p.lue != true { r.append("non lue") }
        if avecEtat && priseAFaire(p) { r.append("à accuser") }
        return r.joined(separator: " · ")
    }

    /// Chapeau d'abord, puis le corps ; les lignes vides en trop sont retirées.
    public static func texte(_ p: PublicationFil) -> String {
        let morceaux = [p.chapeau, p.corps].compactMap { $0?.trimmingCharacters(in: .whitespacesAndNewlines) }.filter { !$0.isEmpty }
        var t = morceaux.joined(separator: "\n\n")
        while t.contains("\n\n\n") { t = t.replacingOccurrences(of: "\n\n\n", with: "\n\n") }
        return t
    }
}

/// ANN-199 : menus publiés et cours annulés du jour.
public struct InformationsDuJour: Decodable, Equatable, Sendable {
    public let menus: [String]
    public let coursAnnules: [String]
}

public extension ApiClient {
    /// `GET /publications/jour` : la journée d'un enfant (famille) ou la sienne (élève).
    func informationsDuJour(_ eleveId: String? = nil) async throws -> InformationsDuJour {
        try await get("/publications/jour" + (eleveId.map { "?eleve_id=\(seg($0))" } ?? ""))
    }
}

public extension ApiClient {
    /// `GET /publications/fil` : les informations adressées à ce compte.
    func filAnnonces() async throws -> [PublicationFil] { try await get(Annonces.cheminFil) }
    /// `GET /publications/mes-attentes` : ce que les campagnes attendent encore, enfant par enfant.
    func mesAttentes() async throws -> [MonAttente] { try await get(Annonces.cheminMesAttentes) }
    /// `POST /publications/{id}/lue` : accusé de lecture (idempotent côté serveur) ; `cle` rejouée en cas de doute.
    func accuserLecture(_ id: String, cle: String? = nil) async throws -> AccuseLecture {
        try decoder(try await envoyer("POST", Annonces.lue(seg(id)), corps: Data("{}".utf8), cle: cle))
    }
}

public extension ApiClient {
    /// `POST /publications/{id}/prise-de-connaissance` : le geste, horodaté par le serveur (idempotent tant qu'aucune correction de fond).
    func prendreConnaissance(_ id: String, cle: String? = nil) async throws -> PriseConnaissance {
        try decoder(try await envoyer("POST", Annonces.priseDeConnaissance(seg(id)), corps: Data("{}".utf8), cle: cle))
    }
}

extension Module {
    /// Informations (socle 17) : le fil des publications adressées à la personne. Tous les profils.
    public static let annonces = Module(id: "annonces", titre: "Informations", ordre: 199, symbole: "megaphone")
}

extension DeclarationModule {
    public static let annonces = DeclarationModule(.annonces) { _ in true }
}
