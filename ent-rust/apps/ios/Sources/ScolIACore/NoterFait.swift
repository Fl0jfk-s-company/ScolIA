import Foundation

/// « Noter un fait » (discipline, socle 13, lot D1) : logique d'écran pure, miroir d'`NoterFait.kt`. Le serveur décide de
/// tout (droit `discipline.observer`, portée sur l'élève, contenu visible de la famille) ; ici on borne la saisie et on
/// dit les choses en clair. La visibilité n'est envoyée que si le professeur a choisi : sinon le réglage de
/// l'établissement s'applique.
public enum NoterFait {
    public static let texteMax = 300
    /// Intention de l'envoi : la clé d'idempotence est gardée après une coupure, donc elle suit le contenu (un fait modifié est un autre fait).
    public static func intention(_ c: ObservationBody) -> String {
        "observer:\(c.eleves.joined(separator: ",")):\(c.sens)|\(c.categorieId ?? "")|\(c.visibleFamille.map { String($0) } ?? "nil")|\(c.texte)"
    }

    public static let messageCoupure = "Le fait n'est peut-être pas parti. Réessaie : il ne sera pas noté deux fois."

    public enum Sens: String, CaseIterable, Sendable {
        case positive, negative
        public var libelle: String { self == .positive ? "Positive" : "À signaler" }
    }

    public static func texte(_ saisie: String) -> String { saisie.trimmingCharacters(in: .whitespacesAndNewlines) }

    public static func erreurTexte(_ saisie: String) -> String? {
        let t = texte(saisie)
        if t.isEmpty { return "Écris ce que tu as constaté." }
        if t.unicodeScalars.count > texteMax { return "\(texteMax) caractères au plus." }
        return nil
    }

    /// Catégories proposées : les actives seulement, dans l'ordre de l'établissement.
    public static func categories(_ liste: [CategorieFait]) -> [CategorieFait] {
        liste.filter(\.actif).sorted { ($0.ordre, $0.libelle) < ($1.ordre, $1.libelle) }
    }

    /// Corps à envoyer ; `nil` si la saisie est invalide.
    public static func corps(eleveId: String, sens: Sens, categorieId: String?, texte saisie: String, visibleFamille: Bool?) -> ObservationBody? {
        guard erreurTexte(saisie) == nil else { return nil }
        return ObservationBody(eleves: [eleveId], sens: sens.rawValue, categorieId: categorieId, texte: texte(saisie), visibleFamille: visibleFamille)
    }

    public static func confirmation(sens: Sens, visibleFamille: Bool?, nom: String) -> String {
        let famille: String
        switch visibleFamille {
        case true?: famille = "La famille le verra."
        case false?: famille = "La famille ne le verra pas."
        case nil: famille = sens == .positive ? "La famille le verra, sauf réglage contraire de l'établissement." : "La famille ne le verra pas, sauf réglage contraire de l'établissement."
        }
        return "Noter ce fait pour \(nom) ? \(famille)"
    }
}

// MARK: - Discipline : noter un fait (socle 13, lot D1)

/// Une catégorie de fait de l'établissement. Les drapeaux légaux (engagement, conseil) restent au serveur.
public struct CategorieFait: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let codeScolia: String
    public let libelle: String
    public let actif: Bool
    public let ordre: Int

    public init(id: String, codeScolia: String, libelle: String, actif: Bool = true, ordre: Int = 0) {
        self.id = id
        self.codeScolia = codeScolia
        self.libelle = libelle
        self.actif = actif
        self.ordre = ordre
    }
}

/// Corps de `POST /discipline/observations` : `sens` = `positive` ou `negative` ; `visibleFamille` absent = réglage de l'établissement.
public struct ObservationBody: Codable, Equatable, Sendable {
    public let eleves: [String]
    public let sens: String
    public let categorieId: String?
    public let texte: String
    public let visibleFamille: Bool?

    public init(eleves: [String], sens: String, categorieId: String? = nil, texte: String, visibleFamille: Bool? = nil) {
        self.eleves = eleves
        self.sens = sens
        self.categorieId = categorieId
        self.texte = texte
        self.visibleFamille = visibleFamille
    }
}

/// L'observation enregistrée pour un élève.
public struct ObservationFait: Codable, Identifiable, Equatable, Sendable {
    public let id: String
    public let eleveId: String
    public let sens: String
    public let categorieId: String?
    public let texte: String
    public let visibleFamille: Bool
    public let etat: String

    public init(id: String, eleveId: String, sens: String, categorieId: String? = nil, texte: String, visibleFamille: Bool = false, etat: String = "") {
        self.id = id
        self.eleveId = eleveId
        self.sens = sens
        self.categorieId = categorieId
        self.texte = texte
        self.visibleFamille = visibleFamille
        self.etat = etat
    }
}

public extension ApiClient {
    // MARK: Discipline : noter un fait (socle 13, lot D1)

    /// Catégories de faits de l'établissement (liste d'établissement, jamais saisie libre) ; inactives comprises.
    func categoriesDiscipline() async throws -> [CategorieFait] { try await get("/discipline/categories") }

    /// Observation sur un ou plusieurs élèves (201 : une observation par élève). Le serveur juge portée et contenu.
    func noterFait(_ body: ObservationBody, cle: String? = nil) async throws -> [ObservationFait] {
        try decoder(try await envoyer("POST", "/discipline/observations", corps: try Self.encodeur.encode(body), cle: cle))
    }
}
