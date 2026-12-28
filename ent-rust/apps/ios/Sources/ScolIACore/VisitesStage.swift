import Foundation

// Mes stagiaires (socle 39, lot ST4), référent, miroir de `VisitesStage.kt`. Planification détaillée, historique et
// évaluation de l'accueil : web. Rien n'est gardé hors ligne.

public struct Stagiaire: Decodable, Equatable, Identifiable, Sendable {
    public let stageId: String
    public let eleve: String
    public let organisme: String

    public var id: String { stageId }
}

public struct VisiteAFaire: Decodable, Equatable, Identifiable, Sendable {
    public let stageId: String
    /// Absent : contact exigé que personne n'a encore prévu.
    public let visiteId: String?
    public let typeVisite: String
    public let modalite: String
    public let prevueLe: String?
    public let enRetard: Bool

    public var id: String { visiteId ?? "\(stageId)-\(typeVisite)" }
}

public extension Module {
    static let mesStagiaires = Module(id: "mesStagiaires", titre: "Mes stagiaires", ordre: 216, symbole: "briefcase")
}

public extension DeclarationModule {
    /// Le référent est un professeur : il ne tient souvent aucun droit d'établissement sur les stages.
    static let mesStagiaires = DeclarationModule(.mesStagiaires) {
        $0.profil == .personnel && ($0.a("appel.faire") || $0.aEtablissement("stages.preparer"))
    }
}

public extension ApiClient {
    func mesStagiaires() async throws -> [Stagiaire] { try await get("/stages/suivis") }

    func visitesAFaire() async throws -> [VisiteAFaire] { try await get("/stages/visites") }

    func prevoirVisite(_ stageId: String, type: String, jour: String) async throws {
        let corps = try JSONEncoder().encode(["type_visite": type, "modalite": "sur_place", "prevue_le": jour])
        _ = try await envoyer("POST", VisitesStage.chemin(stageId), corps: corps)
    }

    /// Le serveur accepte le même compte rendu renvoyé deux fois (réseau coupé).
    func compteRenduVisite(_ stageId: String, visite: String, texte: String, present: Bool?, securite: Bool?) async throws {
        struct Corps: Encodable {
            let compte_rendu: String
            let presence_constatee: Bool?
            let securite_ok: Bool?
        }
        let corps = try JSONEncoder().encode(Corps(compte_rendu: texte, presence_constatee: present, securite_ok: securite))
        _ = try await envoyer("POST", "\(VisitesStage.chemin(stageId))/\(seg(visite))/compte-rendu", corps: corps)
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum VisitesStage {
    public static func chemin(_ stageId: String) -> String { "/stages/dossiers/\(seg(stageId))/visites" }

    public static func libelle(_ type: String) -> String {
        switch type {
        case "debut": return "Prise de contact au début"
        case "suivi": return "Suivi"
        case "rencontre": return "Rencontre avec l'élève et le tuteur"
        case "evaluation": return "Bilan d'évaluation"
        case "supplementaire": return "Visite supplémentaire"
        default: return "Visite"
        }
    }

    public static func detail(_ v: VisiteAFaire) -> String {
        let moyen = v.modalite == "telephone" ? "par téléphone" : v.modalite == "visio" ? "en visio" : "sur place"
        let quand = v.prevueLe.map { "prévue le \(MesMissions.jour($0))" } ?? "à prévoir"
        return "\(libelle(v.typeVisite)), \(moyen), \(quand)\(v.enRetard ? " · en retard" : "")"
    }
}
