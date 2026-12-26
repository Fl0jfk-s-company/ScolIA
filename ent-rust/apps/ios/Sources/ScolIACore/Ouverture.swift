import Foundation

// Ouverture de l'ENT (socle 28, MS2, MS3, MS12), miroir de `Ouverture.kt`. Source : `SessionPortail`
// (`ent-types/src/portail_perso.rs`), route `GET /portail/session`. Une porte fermée remplace l'appli par une page d'information ; un
// module fermé quitte le menu ; un contrat suspendu met tout en lecture seule. Le serveur refuse de toute façon.

public struct RegimeModule: Decodable, Sendable, Equatable {
    public let code: String?
    public let regime: String?
}

public struct EtatModules: Decodable, Sendable, Equatable {
    public let fermes: [String]?
    public let regimes: [RegimeModule]?
    public let lectureSeule: Bool?

    enum CodingKeys: String, CodingKey {
        case fermes, regimes
        case lectureSeule = "lecture_seule"
    }
}

public struct PorteFermee: Decodable, Sendable, Equatable {
    public let message: String?
    public let prevueLe: String?

    enum CodingKeys: String, CodingKey {
        case message
        case prevueLe = "prevue_le"
    }
}

public struct SessionPortail: Decodable, Sendable, Equatable {
    public let modules: EtatModules?
    public let porteFermee: PorteFermee?

    enum CodingKeys: String, CodingKey {
        case modules
        case porteFermee = "porte_fermee"
    }
}

public enum Ouverture {
    public static let lectureSeule = "Lecture seule : le contrat de l'établissement est suspendu. Vos données restent consultables."
    static let doublon = "Doublon : l'outil officiel fait foi. Ce qui est saisi ici sert à comparer."
    static let suivi = "Suivi : ScolIA calcule pour information, sans effet officiel."

    /// Écrans de l'appli par module du serveur ; un écran absent d'ici fait partie du cœur.
    private static let ecrans: [String: [String]] = [
        "cdi": ["cdi", "cdiComptoir"],
        "conseils": ["conseilsClasse", "conseilsSeance"],
        "orientation": ["orientation"],
        "examens": ["examens", "examensCentre", "mesConvocations", "surveillanceExamen"],
        "stages": ["stages", "conventionsStage"],
        "apprentissage": ["apprentissage"],
        "postbac": ["colles", "mon_bts", "mon_colloscope"],
        "internat": ["internatFamille", "internatInstallation", "internatNuit", "internatVoeux"],
        "restauration": ["cantine", "repas"],
        "transports": ["transport"],
        "periscolaire": ["periscolaire", "activitesEnfant"],
        "voyages": ["voyages", "engagementVoyage", "maPartVoyage"],
        "materiel": ["materiel"],
        "rencontres": ["rencontres"],
        "partenariats": ["partenariats"],
        "instances": ["instances"],
        "bourses": ["bourses"],
        "facturation": ["factures", "plansPaiement", "porte_monnaie", "prelevements", "repartitionsPaiement", "relancesFamilles", "mes_recus"],
        "comptabilite": ["demandesAchat", "facturesAViser", "photoFacture", "receptionsAchats", "regieAvances", "notesFrais"],
        "paie": ["arretPaie"],
        "assistant": ["assistantIa"],
        "discipline": ["fileDiscipline", "discipline_famille", "signaler"],
        "cahier": ["agenda", "finSeance"],
        "evaluations": ["notes", "saisieNotes", "bulletins", "appreciations", "releve", "revisionsNotes", "evaluationsNonPubliees"],
        "assiduite": ["appel", "absences", "verificationAppels", "retards", "dossier_assiduite"],
    ]

    public static func moduleServeur(_ ecran: String) -> String? {
        ecrans.first { $0.value.contains(ecran) }?.key
    }

    /// L'espace de la personne sans les écrans des modules fermés. Rien de lu : rien n'est retiré.
    public static func appliquer(_ e: Espace, _ s: SessionPortail?) -> Espace {
        let fermes = s?.modules?.fermes ?? []
        if fermes.isEmpty { return e }
        let gardes = e.modules.filter { m in
            guard let code = moduleServeur(m.id) else { return true }
            return !fermes.contains(code)
        }
        return Espace(
            profil: e.profil, modules: gardes, enrolementRequis: e.enrolementRequis, enseigne: e.enseigne, observe: e.observe,
            punit: e.punit, incident: e.incident, presence: e.presence)
    }

    /// Rappel en tête d'écran : lecture seule d'abord, puis le régime du module.
    public static func bandeau(_ ecran: String, _ s: SessionPortail?) -> String? {
        guard let m = s?.modules else { return nil }
        if m.lectureSeule == true { return lectureSeule }
        guard let code = moduleServeur(ecran) else { return nil }
        switch (m.regimes ?? []).first(where: { $0.code == code })?.regime {
        case "doublon": return doublon
        case "suivi": return suivi
        default: return nil
        }
    }

    public static func datePrevue(_ p: PorteFermee) -> String? {
        AFaire.echeance(p.prevueLe).map { "Date prévue : \($0)." }
    }
}

extension ApiClient {
    public func sessionPortail() async throws -> SessionPortail { try await get("/portail/session") }
}
