import Foundation

// Socle 51, lot PBA5 : libre-service de l'étudiant boursier (miroir de `MaBourseCrous.kt`). Le serveur juge tout ; la vie
// scolaire et la direction travaillent sur le web.

public struct MaDemandeBourse: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let echeance: String
    public let repondue: Bool
    public let reponseTexte: String?
    public let issue: String?
}

public struct MonInformationBourse: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nature: String
    public let dateFait: String
    public let informeLe: String
    public let repondreAvant: String
    public let observation: String?
    public let listeSignee: Bool
}

public struct PersonneBourse: Decodable, Equatable, Identifiable, Sendable {
    public let userId: String
    public let nom: String
    public let designationId: String?
    public var id: String { userId }
}

public struct MonDossierBourse: Decodable, Equatable, Sendable {
    public let boursier: Bool
    public let majeur: Bool
    public let demandes: [MaDemandeBourse]
    public let informations: [MonInformationBourse]
    public let personnes: [PersonneBourse]

    public init(boursier: Bool = false, majeur: Bool = false, demandes: [MaDemandeBourse] = [],
                informations: [MonInformationBourse] = [], personnes: [PersonneBourse] = []) {
        self.boursier = boursier; self.majeur = majeur; self.demandes = demandes
        self.informations = informations; self.personnes = personnes
    }

    /// Rien à montrer : ni bourse, ni demande, ni information.
    public var vide: Bool { !boursier && demandes.isEmpty && informations.isEmpty }
}

private struct AccuseBourse: Decodable { let ok: Bool }

public enum BourseCrous {
    public static let chemin = "/postbac/mon-dossier-bourse"

    public static func libelleDemande(_ d: MaDemandeBourse) -> String {
        switch d.issue {
        case "justifie": return "Absence justifiée"
        case "non_justifie": return "Non justifié"
        case .some: return "Sans réponse dans le délai"
        case .none: return d.repondue ? "Réponse reçue, en cours d'examen" : "Réponse attendue"
        }
    }

    public static func libelleNature(_ nature: String) -> String {
        switch nature {
        case "defaut_assiduite": return "Défaut d'assiduité"
        case "abandon": return "Abandon"
        case "reorientation": return "Réorientation"
        case "alternance": return "Passage en alternance"
        default: return "Absence à un examen"
        }
    }
}

public extension ApiClient {
    func monDossierBourse() async throws -> MonDossierBourse { try await get(BourseCrous.chemin) }

    func repondreJustificatifBourse(_ id: String, texte: String) async throws {
        let _: AccuseBourse = try await post("\(BourseCrous.chemin)/justificatifs/\(seg(id))", ["texte": texte])
    }

    func observerListeCrous(_ id: String, texte: String) async throws {
        let _: AccuseBourse = try await post("\(BourseCrous.chemin)/informations/\(seg(id))", ["texte": texte])
    }

    func designerDestinataireBourse(_ userId: String) async throws {
        let _: AccuseBourse = try await post("\(BourseCrous.chemin)/designations", ["user_id": userId])
    }

    func retirerDestinataireBourse(_ designation: String) async throws {
        let _: AccuseBourse = try await post("\(BourseCrous.chemin)/designations/\(seg(designation))/revoquer", [:])
    }
}
