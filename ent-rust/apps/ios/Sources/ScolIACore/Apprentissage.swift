import Foundation

// Apprentissage (socle 51, lots PBA9 et PBA10), lecture seule. Miroir de `Apprentissage.kt` : l'apprenti voit son contrat, ses
// visites (jamais le compte rendu du formateur), ses entretiens et son livret ; le personnel qui suit les apprentis voit les contrats
// suivis et les alertes. Saisies, signatures, dérogations et échanges avec le CFA restent sur le web (D-003). Décodé avec
// `.convertFromSnakeCase`.

public struct VisiteApprenti: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let prevueLe: String
    public let lieu: String?
    /// `planifiee`, `confirmee`, `realisee` ou `annulee`.
    public let etat: String
    public init(id: String, prevueLe: String, lieu: String? = nil, etat: String) {
        self.id = id; self.prevueLe = prevueLe; self.lieu = lieu; self.etat = etat
    }
}

public struct EntretienApprenti: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let tenuLe: String
    public let compteRendu: String
    /// `brouillon` ou `signe`.
    public let etat: String
    public let signeParMoi: Bool
    public init(id: String, tenuLe: String, compteRendu: String, etat: String, signeParMoi: Bool = false) {
        self.id = id; self.tenuLe = tenuLe; self.compteRendu = compteRendu; self.etat = etat; self.signeParMoi = signeParMoi
    }
}

/// `GET /apprentissage/mes-contrats`.
public struct MonContrat: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let diplomeCode: String
    public let debut: String
    public let fin: String
    public let etat: String
    public let visites: [VisiteApprenti]
    public let entretiens: [EntretienApprenti]

    enum CodingKeys: String, CodingKey { case id, diplomeCode, debut, fin, etat, visites, entretiens }

    public init(id: String, diplomeCode: String, debut: String, fin: String, etat: String,
                visites: [VisiteApprenti] = [], entretiens: [EntretienApprenti] = []) {
        self.id = id; self.diplomeCode = diplomeCode; self.debut = debut; self.fin = fin; self.etat = etat
        self.visites = visites; self.entretiens = entretiens
    }

    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        diplomeCode = try c.decode(String.self, forKey: .diplomeCode)
        debut = try c.decode(String.self, forKey: .debut)
        fin = try c.decode(String.self, forKey: .fin)
        etat = try c.decode(String.self, forKey: .etat)
        visites = try c.decodeIfPresent([VisiteApprenti].self, forKey: .visites) ?? []
        entretiens = try c.decodeIfPresent([EntretienApprenti].self, forKey: .entretiens) ?? []
    }
}

public struct LigneLivretMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let elementCode: String
    public let elementLibelle: String
    public let observeLe: String
    /// `formateur` ou `apprenti`.
    public let role: String
    public let appreciation: String
    public let niveau: Int?
    public init(id: String, elementCode: String, elementLibelle: String, observeLe: String, role: String, appreciation: String, niveau: Int? = nil) {
        self.id = id; self.elementCode = elementCode; self.elementLibelle = elementLibelle; self.observeLe = observeLe
        self.role = role; self.appreciation = appreciation; self.niveau = niveau
    }
}

public struct ContratSuiviMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
    public let prenom: String
    public let diplomeCode: String
    public let debut: String
    public let fin: String
    public let etat: String
    public init(id: String, nom: String, prenom: String, diplomeCode: String, debut: String, fin: String, etat: String) {
        self.id = id; self.nom = nom; self.prenom = prenom; self.diplomeCode = diplomeCode
        self.debut = debut; self.fin = fin; self.etat = etat
    }
}

public struct AlerteMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let contratId: String
    public let nature: String
    public let description: String
    public init(id: String, contratId: String, nature: String, description: String) {
        self.id = id; self.contratId = contratId; self.nature = nature; self.description = description
    }
}

/// `GET /apprentissage/mon-calendrier` : un jour du calendrier d'alternance de l'apprenti (`centre`, `entreprise` ou `conge`).
public struct JourAlternance: Decodable, Equatable, Identifiable, Sendable {
    public let jour: String
    public let lieu: String
    public var id: String { jour }
    public init(jour: String, lieu: String) { self.jour = jour; self.lieu = lieu }
}

/// `GET /postbac/mon-statut` : une période du statut d'apprenant de l'apprenti (`au` absent tant qu'elle est ouverte).
public struct PeriodeStatutMobile: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let statut: String
    public let du: String
    public let au: String?
    public init(id: String, statut: String, du: String, au: String?) { self.id = id; self.statut = statut; self.du = du; self.au = au }
}

public extension Module {
    static let apprentissage = Module(id: "apprentissage", titre: "Apprentissage", ordre: 192, symbole: "list.bullet")
}

public enum CheminsApprentissage {
    public static let mesContrats = "/apprentissage/mes-contrats"
    public static let contrats = "/apprentissage/contrats"
    public static let alertes = "/apprentissage/alertes"
    public static func monCalendrier(du: String, au: String) -> String {
        "/apprentissage/mon-calendrier?du=\(seg(du))&au=\(seg(au))"
    }
    public static let monStatut = "/postbac/mon-statut"
    public static func monLivret(_ id: String) -> String { "/apprentissage/mon-livret/\(seg(id))" }
}

public extension ApiClient {
    func mesContratsApprentissage() async throws -> [MonContrat] { try await get(CheminsApprentissage.mesContrats) }
    func monLivret(_ contrat: String) async throws -> [LigneLivretMobile] { try await get(CheminsApprentissage.monLivret(contrat)) }
    func monCalendrierAlternance(du: String, au: String) async throws -> [JourAlternance] {
        try await get(CheminsApprentissage.monCalendrier(du: du, au: au))
    }
    func monStatutApprenant() async throws -> [PeriodeStatutMobile] { try await get(CheminsApprentissage.monStatut) }
    func contratsSuivis() async throws -> [ContratSuiviMobile] { try await get(CheminsApprentissage.contrats) }
    func alertesApprentissage() async throws -> [AlerteMobile] { try await get(CheminsApprentissage.alertes) }
}

public enum Apprentissage {
    /// Visible de l'apprenti (profil élève) et du personnel qui suit les apprentis ; le serveur reste seul juge.
    public static let declaration = DeclarationModule(.apprentissage) { c in
        c.profil == .eleve || (c.profil == .personnel && c.aEtablissement("apprentissage.livret"))
    }

    public static func libelleEtatContrat(_ etat: String) -> String {
        switch etat {
        case "projet": return "En préparation"
        case "signe": return "Signé"
        case "depose": return "Déposé"
        case "en_cours": return "En cours"
        case "suspendu": return "Suspendu"
        case "rompu": return "Rompu"
        case "termine": return "Terminé"
        default: return etat
        }
    }

    public static func libelleEtatVisite(_ etat: String) -> String {
        switch etat {
        case "planifiee": return "Planifiée"
        case "confirmee": return "Confirmée par le maître d'apprentissage"
        case "realisee": return "Réalisée"
        case "annulee": return "Annulée"
        default: return etat
        }
    }

    public static func libelleEntretien(_ e: EntretienApprenti) -> String {
        if e.etat == "signe" { return "Signé par les trois parties" }
        if e.signeParMoi { return "Vous avez signé ; en attente des autres parties" }
        return "À signer sur le web"
    }

    public static func libelleNature(_ nature: String) -> String {
        switch nature {
        case "risque_rupture": return "Risque de rupture"
        case "difficulte": return "Difficulté"
        default: return "Autre"
        }
    }

    public static func libelleLieu(_ lieu: String) -> String {
        switch lieu {
        case "centre": return "Au centre de formation"
        case "entreprise": return "En entreprise"
        case "conge": return "Congé"
        default: return lieu
        }
    }

    public static func libelleStatut(_ statut: String) -> String {
        switch statut {
        case "scolaire": return "Élève"
        case "etudiant": return "Étudiant"
        case "apprenti": return "Apprenti"
        case "apprenti_sans_contrat": return "Apprenti sans contrat"
        case "stagiaire_formation_continue": return "Stagiaire de la formation continue"
        default: return "Autre"
        }
    }

    public static func libellePeriode(du: String, au: String?) -> String {
        if let au { return "du \(du) au \(au) (exclu)" }
        return "depuis le \(du)"
    }

    public static func libelleRole(_ role: String) -> String { role == "apprenti" ? "Vous" : "Formateur" }

    public static func niveau(_ n: Int?) -> String { n.map { "niveau \($0) sur 4" } ?? "sans niveau" }
}

/// Une demi-journée d'absence transmise à l'employeur : jamais de motif.
public struct LigneRecapEmployeur: Decodable, Equatable, Sendable {
    public let jour: String
    /// `matin` ou `apres_midi`.
    public let periode: String
    public let minutesManquees: Int
    public let justifiee: Bool
}

/// `GET /apprentissage/mes-recaps` : ce qui part (ou est parti) à l'employeur pour une semaine.
public struct RecapEmployeur: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let du: String
    public let au: String
    public let valideLe: String?
    public let signalement: String?
    public let lignes: [LigneRecapEmployeur]

    public var libelle: String {
        if valideLe != nil { return "Envoyé à votre employeur" }
        if signalement != nil { return "Erreur signalée, en cours de vérification" }
        return "Pas encore envoyé"
    }
}

public extension ApiClient {
    func mesRecapsEmployeur() async throws -> [RecapEmployeur] { try await get("/apprentissage/mes-recaps") }

    func signalerRecapEmployeur(_ recap: String, texte: String) async throws {
        _ = try await envoyer("POST", "/apprentissage/mes-recaps/\(seg(recap))/signaler", corps: try JSONEncoder().encode(["texte": texte]))
    }
}
