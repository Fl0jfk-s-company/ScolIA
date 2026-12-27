import Foundation

// « Mon espace RH » (socle 49, lot RH-S1) : mes échéances et mes visites, en lecture seule. Miroir de `PaieMoi.kt`.
//
// Le serveur décide de tout (`ent-api/src/paie_moi.rs`) : le salarié est retrouvé par sa session, l'avis d'une visite ne
// sort jamais, les échéances de l'employeur (DPAE, DSN) ne sortent pas. Ce fichier copie les DTO
// (`ent-types/src/paie_moi.rs`), appelle les deux routes et porte les textes de l'écran. Les bulletins viendront du coffre
// de documents quand le lot RH16 les y déposera : rien ici n'en simule. Fichier à part (extensions).

// MARK: - Modèles (décodés avec `.convertFromSnakeCase`)

public struct MonEcheance: Decodable, Equatable, Sendable {
    public let nature: String
    public let le: String
    public let niveau: String
    public let joursRestants: Int
    public init(nature: String, le: String, niveau: String, joursRestants: Int) {
        self.nature = nature; self.le = le; self.niveau = niveau; self.joursRestants = joursRestants
    }
}

public struct MaVisite: Decodable, Equatable, Sendable {
    public let motif: String
    public let etat: String
    public let prevueLe: String?
    public let realiseeLe: String?
    public init(motif: String, etat: String, prevueLe: String? = nil, realiseeLe: String? = nil) {
        self.motif = motif; self.etat = etat; self.prevueLe = prevueLe; self.realiseeLe = realiseeLe
    }
}

/// Une de mes formations obligatoires.
public struct MaFormationObligatoire: Decodable, Equatable, Sendable {
    public let typeHabilitation: String
    public let echeance: String?
    public let statut: String
}

/// Mon IBAN chez un employeur : des masques seulement.
public struct MonIban: Decodable, Equatable, Sendable {
    public let salarieId: String
    public let employeur: String
    public let ibanMasque: String?
    public let enAttenteMasque: String?
    public let dernierRefus: String?
}

// MARK: - Appels

public enum CheminsPaieMoi {
    public static let echeances = "/rh/moi/echeances"
    public static let visites = "/rh/moi/visites"
    public static let iban = "/rh/moi/iban"
    public static let obligations = "/rh/moi/obligations"
}

public extension ApiClient {
    /// Mes échéances ouvertes. Jamais mises en cache hors ligne : elles sont datées.
    func paieMesEcheances() async throws -> [MonEcheance] { try await get(CheminsPaieMoi.echeances) }

    /// Mes visites (motif, état, dates), sans l'avis.
    func paieMesVisites() async throws -> [MaVisite] { try await get(CheminsPaieMoi.visites) }

    func paieMesObligations() async throws -> [MaFormationObligatoire] { try await get(CheminsPaieMoi.obligations) }

    func paieMesIbans() async throws -> [MonIban] { try await get(CheminsPaieMoi.iban) }

    /// Demande un changement d'IBAN, confirmé par le mot de passe ; une autre personne le valide. Réponse sans corps.
    func paieDemanderMonIban(salarieId: String, iban: String, motDePasse: String) async throws {
        let corps = ["iban": iban.trimmingCharacters(in: .whitespacesAndNewlines), "mot_de_passe": motDePasse]
        _ = try await envoyer("POST", "\(CheminsPaieMoi.iban)/\(seg(salarieId))", corps: try JSONEncoder().encode(corps))
    }
}

// MARK: - Logique d'écran (mêmes textes que le web et Android)

public enum PaieMoi {
    public static let aucuneEcheance = "Rien à signaler : aucune échéance ouverte vous concernant."
    public static let aucuneVisite = "Aucune visite enregistrée."
    public static let sansDossier = "Votre dossier RH n'est pas encore ouvert. Voyez le secrétariat."
    public static let avisConfidentiel = "L'avis du service de santé au travail ne figure jamais ici."

    public static func libelleNature(_ code: String) -> String {
        switch code {
        case "fin_essai": return "Fin de période d'essai"
        case "fin_cdd": return "Fin de CDD"
        case "visite": return "Visite d'information et de prévention"
        case "entretien_parcours": return "Entretien de parcours professionnel"
        case "bilan_8_ans": return "Bilan à huit ans"
        case "titre_sejour": return "Titre de séjour"
        default: return "Échéance"
        }
    }

    public static func libelleNiveau(_ code: String) -> String {
        switch code {
        case "depassee": return "Dépassée"
        case "aujourdhui": return "Aujourd'hui"
        case "proche": return "Proche"
        default: return "À venir"
        }
    }

    public static func libelleFormation(_ code: String) -> String {
        switch code {
        case "sst": return "Sauveteur secouriste du travail"
        case "incendie": return "Sécurité incendie"
        case "electrique": return "Habilitation électrique"
        case "hygiene_alimentaire": return "Hygiène alimentaire"
        case "produits_chimiques": return "Produits chimiques"
        case "travail_en_hauteur": return "Travail en hauteur"
        case "caces": return "Conduite d'engins (CACES)"
        default: return "Formation obligatoire"
        }
    }

    public static func libelleSituation(_ code: String) -> String {
        switch code {
        case "manquante": return "Manquante"
        case "expiree": return "Périmée"
        case "a_renouveler": return "À renouveler"
        default: return "À jour"
        }
    }

    /// « Aucune attestation », « Périmée depuis le… », « À recycler avant le… », « Valable jusqu'au… ».
    public static func phraseFormation(_ f: MaFormationObligatoire) -> String {
        if f.statut == "manquante" { return "Aucune attestation" }
        guard let e = f.echeance else { return "Sans échéance" }
        switch f.statut {
        case "expiree": return "Périmée depuis le \(date(e))"
        case "a_renouveler": return "À recycler avant le \(date(e))"
        default: return "Valable jusqu'au \(date(e))"
        }
    }

    public static func libelleMotif(_ code: String) -> String {
        switch code {
        case "embauche": return "Visite d'embauche"
        case "periodique": return "Visite périodique"
        case "reprise": return "Visite de reprise"
        case "pre_reprise": return "Visite de pré-reprise"
        case "suivi_renforce": return "Suivi renforcé"
        default: return "Visite"
        }
    }

    public static func libelleEtat(_ code: String) -> String {
        switch code {
        case "a_demander": return "À demander"
        case "demandee": return "Demandée"
        case "realisee": return "Réalisée"
        default: return "En cours"
        }
    }

    /// « Dans 8 jours », « Demain », « Aujourd'hui », « En retard de 6 jours ».
    public static func phraseDelai(_ jours: Int) -> String {
        switch jours {
        case 0: return "Aujourd'hui"
        case 1: return "Demain"
        case let j where j > 1: return "Dans \(j) jours"
        case -1: return "En retard d'un jour"
        default: return "En retard de \(-jours) jours"
        }
    }

    private static let mois = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
                               "septembre", "octobre", "novembre", "décembre"]

    /// « 15 décembre 2026 » depuis `AAAA-MM-JJ` ; une date illisible est rendue telle quelle (sans dépendre de la locale).
    public static func date(_ iso: String) -> String {
        let p = iso.split(separator: "-")
        guard p.count == 3, let a = Int(p[0]), let m = Int(p[1]), let j = Int(p[2]), (1...12).contains(m), (1...31).contains(j) else {
            return iso
        }
        return "\(j) \(mois[m - 1]) \(a)"
    }

    /// Par date puis par nature (le serveur trie déjà ; garde-fou local).
    public static func trierEcheances(_ l: [MonEcheance]) -> [MonEcheance] {
        l.sorted { ($0.le, $0.nature) < ($1.le, $1.nature) }
    }

    /// « Prévue le 20 décembre 2026 », « Réalisée le 3 novembre 2026 », sinon vide.
    public static func detailVisite(_ v: MaVisite) -> String {
        if let r = v.realiseeLe { return "Réalisée le \(date(r))" }
        if let p = v.prevueLe { return "Prévue le \(date(p))" }
        return ""
    }
}
