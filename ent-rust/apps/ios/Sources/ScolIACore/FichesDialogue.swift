import Foundation

// Fiches de dialogue d'orientation (socle 23) : famille et élève. Miroir de `FichesDialogue.kt`. Le serveur juge tout et dit,
// fiche par fiche, ce que la personne peut faire (`actions`). Décodé avec `.convertFromSnakeCase`.

public struct MaFicheDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String
    public let elevePrenom: String
    public let campagne: String
    public let statut: String
    public let prochaineAction: String
    public let aFaire: Bool
}

public struct DestinationDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct ChoixDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct QuestionDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let destinationId: String?
    public let nature: String
    public let libelle: String
    public let minChoix: Int
    public let maxChoix: Int
    public let choix: [ChoixDialogue]
    public init(id: String, destinationId: String?, nature: String, libelle: String, minChoix: Int = 0, maxChoix: Int = 1, choix: [ChoixDialogue] = []) {
        self.id = id; self.destinationId = destinationId; self.nature = nature; self.libelle = libelle
        self.minChoix = minChoix; self.maxChoix = maxChoix; self.choix = choix
    }
}

public struct VoeuDialogue: Decodable, Equatable, Sendable {
    public let rang: Int
    public let destinationId: String
    public let destination: String
    public let etablissementSouhaite: String?
    public let reponses: [String]
}

public struct DepotDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let etape: String
    public let signataire: String
    public let deposeLe: String
    public let commentaire: String?
    public let voeux: [VoeuDialogue]
}

public struct AvisDialogue: Decodable, Equatable, Sendable {
    public let moment: String
    public let destination: String
    public let avis: String
    public let options: String?
    public let motif: String?
}

public struct DecisionDialogue: Decodable, Equatable, Sendable {
    public let destination: String
    public let motivation: String?
    public let limiteReponse: String
    public let reponse: String?
}

public struct AppelDialogue: Decodable, Equatable, Sendable {
    public let etat: String
    public let motifFamille: String
    public let commission: String?
    public let commissionLe: String?
    public let issue: String?
    public let destination: String?
    public let observations: String?
}

public struct ActionsFicheDialogue: Decodable, Equatable, Sendable {
    public let deposer: String?
    public let confirmer: Bool
    public let avisEleve: Bool
    public let repondreDecision: Bool
    public let retirerAppel: Bool
    /// Accepter, contester ou retirer demande une nouvelle identification par passkey.
    public let preuvePasskey: Bool?
}

public struct FicheDialogue: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let campagne: String
    public let eleveNom: String
    public let statut: String
    public let prochaineAction: String
    public let destinations: [DestinationDialogue]
    public let questions: [QuestionDialogue]
    public let depots: [DepotDialogue]
    public let avis: [AvisDialogue]
    public let avisEleve: String?
    public let decision: DecisionDialogue?
    public let appel: AppelDialogue?
    public let procedureAppel: String
    public let actions: ActionsFicheDialogue
}

public struct ReponseQuestionDialogueBody: Encodable, Sendable {
    public let questionId: String
    public let choix: [String]
    public let texte: String?
    public init(questionId: String, choix: [String], texte: String?) { self.questionId = questionId; self.choix = choix; self.texte = texte }
}

public struct VoeuDialogueBody: Encodable, Sendable {
    public let destinationId: String
    public let reponses: [ReponseQuestionDialogueBody]
    public init(destinationId: String, reponses: [ReponseQuestionDialogueBody]) { self.destinationId = destinationId; self.reponses = reponses }
}

public struct DepotDialogueBody: Encodable, Sendable {
    public let etape: String
    public let voeux: [VoeuDialogueBody]
    public let commentaire: String?
    public let signature: String
    public init(etape: String, voeux: [VoeuDialogueBody], commentaire: String?, signature: String) {
        self.etape = etape; self.voeux = voeux; self.commentaire = commentaire; self.signature = signature
    }
}

struct AccordDialogueBody: Encodable, Sendable { let accord: Bool; let motif: String? }
struct AvisEleveDialogueBody: Encodable, Sendable { let texte: String }
/// L'assertion passkey d'un geste. Le JSON WebAuthn est gardé tel quel : l'encodeur commun renommerait ses clés.
public struct PreuveDialogue: Sendable {
    public let defiId: String
    public let credential: Data

    var objet: [String: Any] {
        ["defi_id": defiId, "credential": (try? JSONSerialization.jsonObject(with: credential)) ?? [String: Any]()]
    }
}

struct DefiDialogue: Decodable, Sendable {
    let defiId: String
    let options: JSONValue

    enum CodingKeys: String, CodingKey {
        case defiId = "defi_id"
        case options
    }
}

/// Libellés et contrôles de saisie (identiques au web et à Android).
public enum FichesDialogue {
    public static let voeuxMax = 3

    public static func statut(_ code: String) -> String {
        switch code {
        case "attente_famille": return "Attente de la famille"
        case "attente_second": return "Attente du second responsable"
        case "conflit": return "Désaccord entre responsables"
        case "attente_conseil": return "Attente du conseil de classe"
        case "attente_decision": return "Attente de la décision"
        case "attente_reponse": return "Attente de la réponse à la décision"
        case "a_notifier": return "Décision à notifier"
        case "delai_passe": return "Délai passé, à constater"
        case "refusee": return "Décision refusée"
        case "appel": return "Appel en cours"
        case "definitive": return "Orientation définitive"
        case "retiree": return "Fiche retirée"
        default: return "État inconnu"
        }
    }

    public static func etape(_ nature: String) -> String {
        switch nature {
        case "demande_provisoire": return "Vœux provisoires"
        case "demande_definitive": return "Vœux définitifs"
        default: return "Vœux"
        }
    }

    public static func avis(_ code: String) -> String {
        switch code {
        case "favorable": return "Favorable"
        case "reserve": return "Réservé"
        case "defavorable": return "Défavorable"
        default: return "Autre"
        }
    }

    public static func appel(_ etat: String) -> String {
        switch etat {
        case "ouvert": return "Ouvert"
        case "transmis": return "Transmis à la commission"
        case "decide": return "Jugé"
        case "retire": return "Retiré"
        case "clos": return "Clos"
        default: return ""
        }
    }

    /// Un envoi exige au moins un vœu, sans doublon ; la signature est celle du compte, posée par le serveur.
    public static func saisieValide(_ destinations: [String]) -> Bool {
        let choisies = destinations.filter { !$0.isEmpty }
        return !choisies.isEmpty && Set(choisies).count == choisies.count
    }

    /// Questions à poser pour la destination choisie : les générales et les siennes.
    public static func questionsPour(_ toutes: [QuestionDialogue], destination: String) -> [QuestionDialogue] {
        toutes.filter { $0.destinationId == nil || $0.destinationId == destination }
    }
}

public enum CheminsFichesDialogue {
    public static let mesFiches = "/orientation/dialogue/mes-fiches"
    public static func fiche(_ id: String) -> String { "/orientation/dialogue/fiches/\(seg(id))" }
}

public extension ApiClient {
    func mesFichesDialogue() async throws -> [MaFicheDialogue] { try await get(CheminsFichesDialogue.mesFiches) }
    func ficheDialogue(_ id: String) async throws -> FicheDialogue { try await get(CheminsFichesDialogue.fiche(id)) }

    private func ecrireDialogue<C: Encodable>(_ id: String, _ suite: String, _ corps: C, cle: String?) async throws {
        _ = try await envoyer("POST", "\(CheminsFichesDialogue.fiche(id))/\(suite)", corps: try Self.encodeur.encode(corps), cle: cle)
    }

    func deposerVoeuxDialogue(_ id: String, _ corps: DepotDialogueBody, cle: String? = nil) async throws {
        try await ecrireDialogue(id, "voeux", corps, cle: cle)
    }

    func confirmerVoeuxDialogue(_ id: String, accord: Bool, motif: String?, cle: String? = nil) async throws {
        try await ecrireDialogue(id, "confirmation", AccordDialogueBody(accord: accord, motif: motif), cle: cle)
    }

    func avisEleveDialogue(_ id: String, texte: String, cle: String? = nil) async throws {
        try await ecrireDialogue(id, "avis-eleve", AvisEleveDialogueBody(texte: texte), cle: cle)
    }

    /// Nouvelle identification avant un geste sur une décision (`accepter`, `contester`, `retirer`).
    func preuveDialogue(_ id: String, geste: String, passkey: AuthentificateurPasskey, rpId: String) async throws -> PreuveDialogue {
        let corps = try JSONSerialization.data(withJSONObject: ["geste": geste])
        let defi: DefiDialogue = try decoder(try await envoyer("POST", "\(CheminsFichesDialogue.fiche(id))/defi", corps: corps), brut: true)
        let demande = try PasskeyPont.demandeConnexion(defi.options, rpIdAttendu: rpId)
        let assertion = try await passkey.signer(demande)
        let credential = try JSONSerialization.data(withJSONObject: PasskeyPont.assertionPourServeur(assertion))
        return PreuveDialogue(defiId: defi.defiId, credential: credential)
    }

    func repondreDecisionDialogue(_ id: String, accepte: Bool, motif: String?, cle: String? = nil, preuve: PreuveDialogue? = nil) async throws {
        var corps: [String: Any] = ["accepte": accepte]
        if let motif { corps["motif"] = motif }
        if let preuve { corps["preuve"] = preuve.objet }
        _ = try await envoyer("POST", "\(CheminsFichesDialogue.fiche(id))/reponse", corps: try JSONSerialization.data(withJSONObject: corps), cle: cle)
    }

    func retirerAppelDialogue(_ id: String, cle: String? = nil, preuve: PreuveDialogue? = nil) async throws {
        var corps = [String: Any]()
        if let preuve { corps["preuve"] = preuve.objet }
        _ = try await envoyer("POST", "\(CheminsFichesDialogue.fiche(id))/appel/retrait", corps: try JSONSerialization.data(withJSONObject: corps), cle: cle)
    }
}
