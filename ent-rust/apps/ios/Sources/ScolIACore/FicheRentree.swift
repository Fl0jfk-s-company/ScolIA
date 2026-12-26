import Foundation

// « Fiche de rentrée » (socle 4, lot A8, famille), miroir de `FicheRentree.kt` : confirmer en un geste (« rien n'a changé ») ou corriger
// chaque section de la fiche du titulaire, puis l'envoyer. Sources : `ent-types/src/fiche_rentree.rs` ; routes
// `GET /fiche-rentree/mes-fiches`, `PUT …/{id}/sections/{section}`, `POST …/{id}/envoyer`. Le serveur décide de tout et revérifie
// l'envoi. Données personnelles : jamais gardées hors ligne.

public struct SectionFiche: Decodable, Equatable, Sendable {
    public let section: String
    /// `a_faire`, `inchange` ou `modifie`.
    public let etat: String
    public let remarque: String?
    public init(section: String, etat: String, remarque: String? = nil) { self.section = section; self.etat = etat; self.remarque = remarque }
}

public struct EnfantFiche: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let prenom: String
    public init(eleveId: String, prenom: String) { self.eleveId = eleveId; self.prenom = prenom }
}

public struct FicheRentree: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let anneeScolaire: String
    public let message: String?
    public let cloturePrevueLe: String?
    /// `a_faire`, `en_cours`, `envoyee`, `traitee`, `dispensee`.
    public let etat: String
    public let enfants: [EnfantFiche]
    public let sections: [SectionFiche]
    public init(id: String, anneeScolaire: String, message: String? = nil, cloturePrevueLe: String? = nil, etat: String,
                enfants: [EnfantFiche] = [], sections: [SectionFiche] = []) {
        self.id = id; self.anneeScolaire = anneeScolaire; self.message = message; self.cloturePrevueLe = cloturePrevueLe
        self.etat = etat; self.enfants = enfants; self.sections = sections
    }
}

public struct ReponseSectionSaisie: Encodable, Equatable, Sendable {
    public let etat: String
    public let remarque: String?
    public init(etat: String, remarque: String? = nil) { self.etat = etat; self.remarque = remarque }
}

public extension Module {
    static let ficheRentree = Module(id: "ficheRentree", titre: "Fiche de rentrée", ordre: 173, symbole: "doc.text")
}

public extension ApiClient {
    func mesFichesRentree() async throws -> [FicheRentree] { try await get("/fiche-rentree/mes-fiches") }

    func repondreSectionFiche(_ ficheId: String, _ section: String, _ corps: ReponseSectionSaisie, cle: String? = nil) async throws -> FicheRentree {
        try decoder(try await envoyer("PUT", "/fiche-rentree/mes-fiches/\(seg(ficheId))/sections/\(seg(section))", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func envoyerFicheRentree(_ ficheId: String, cle: String? = nil) async throws -> FicheRentree {
        try decoder(try await envoyer("POST", "/fiche-rentree/mes-fiches/\(seg(ficheId))/envoyer", corps: Data("{}".utf8), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum FicheRentreeMobile {
    /// Les familles (titulaires) ; le serveur décide des fiches ouvertes pour la personne.
    public static let declaration = DeclarationModule(.ficheRentree) { $0.profil == .famille }

    public static let remarqueMax = 1000
    public static let reponseEnregistree = "Réponse enregistrée."
    public static let envoyee = "Fiche envoyée à l'établissement. Merci."
    public static let aucune = "Aucune fiche de rentrée à remplir : l'établissement n'a pas ouvert de campagne pour vous."
    public static let aideChange = "Le secrétariat met votre dossier à jour. N'écrivez ni mot de passe ni donnée de santé."

    public static func libelleSection(_ code: String) -> String {
        switch code {
        case "coordonnees": return "Vos coordonnées (téléphone, e-mail)"
        case "adresse": return "Votre adresse"
        case "responsables": return "Les responsables de l'enfant"
        case "urgence": return "Les personnes à prévenir en cas d'urgence"
        case "remise": return "Les personnes autorisées à venir chercher l'enfant"
        case "preferences": return "Vos préférences de contact"
        case "consentements": return "Vos autorisations et consentements"
        case "assurance": return "L'assurance scolaire"
        default: return "Autre information"
        }
    }

    public static func libelleEtat(_ etat: String) -> String {
        switch etat {
        case "a_faire": return "À faire"
        case "en_cours": return "En cours"
        case "envoyee": return "Envoyée à l'établissement"
        case "traitee": return "Prise en compte par l'établissement"
        case "dispensee": return "Dispensée"
        default: return "État inconnu"
        }
    }

    /// La famille peut encore répondre et envoyer.
    public static func modifiable(_ f: FicheRentree) -> Bool { f.etat == "a_faire" || f.etat == "en_cours" }

    public static func sectionsRestantes(_ f: FicheRentree) -> Int { f.sections.filter { $0.etat == "a_faire" }.count }

    /// L'envoi est proposé quand toutes les sections ont une réponse (le serveur revérifie).
    public static func peutEnvoyer(_ f: FicheRentree) -> Bool { modifiable(f) && !f.sections.isEmpty && sectionsRestantes(f) == 0 }

    public static func resumeRestant(_ f: FicheRentree) -> String {
        switch sectionsRestantes(f) {
        case 0: return "Toutes les sections sont confirmées : vous pouvez envoyer la fiche."
        case 1: return "Il reste 1 section à confirmer."
        case let n: return "Il reste \(n) sections à confirmer."
        }
    }

    /// « Léa », « Léa et Tom », « Léa, Tom et Zoé » (ordre du serveur).
    public static func libelleEnfants(_ l: [EnfantFiche]) -> String {
        let noms = l.map { $0.prenom.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        switch noms.count {
        case 0: return "vos enfants"
        case 1: return noms[0]
        default: return noms.dropLast().joined(separator: ", ") + " et " + noms[noms.count - 1]
        }
    }

    public static func resumeSection(_ s: SectionFiche) -> String {
        switch s.etat {
        case "inchange": return "Rien n'a changé"
        case "modifie": return "Ça a changé : \(s.remarque ?? "")"
        default: return "Sans réponse"
        }
    }

    /// Remarque nettoyée pour « ça a changé » : 1 à 1 000 caractères, sinon `nil`.
    public static func remarque(_ texte: String) -> String? {
        let t = texte.trimmingCharacters(in: .whitespacesAndNewlines)
        return !t.isEmpty && t.count <= remarqueMax ? t : nil
    }

    public static let inchange = ReponseSectionSaisie(etat: "inchange")

    public static func modifie(_ texte: String) -> ReponseSectionSaisie? { remarque(texte).map { ReponseSectionSaisie(etat: "modifie", remarque: $0) } }

    /// Les fiches à remplir d'abord, puis par année décroissante ; ordre stable.
    public static func trier(_ l: [FicheRentree]) -> [FicheRentree] {
        l.sorted { a, b in
            if modifiable(a) != modifiable(b) { return modifiable(a) }
            if a.anneeScolaire != b.anneeScolaire { return a.anneeScolaire > b.anneeScolaire }
            return a.id < b.id
        }
    }

    public static func intention(_ verbe: String, _ cle: String) -> String { "fiche-rentree-\(verbe):\(cle)" }

    public static func familleRepondre(_ ficheId: String, _ section: String) -> String { intention("repondre", "\(ficheId):\(section):") }

    /// La remarque fait partie de l'intention : la corriger après un échec réseau est une autre réponse (autre clé).
    public static func intentionRepondre(_ ficheId: String, _ section: String, _ r: ReponseSectionSaisie) -> String {
        familleRepondre(ficheId, section) + r.etat + "\u{1F}" + (r.remarque ?? "")
    }
}
