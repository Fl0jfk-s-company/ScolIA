import Foundation

// Assistant IA : l'assistant du personnel sur mobile (socle 30, lot CH9b), miroir de `AssistantIa.kt`. Sources :
// `ent-types/src/ia.rs` et `ent-api/src/ia.rs` (routes `/ia/*`, personnel seulement, droit `ia.utiliser`). Mention « assistant
// automatique » toujours affichée (art. 50, R-CH19) ; texte du modèle rendu en texte, jamais en HTML (R-CH48) ; rien n'est gardé
// hors ligne (R-CH10) ; l'assistant ne confirme jamais lui-même : la personne confirme sur la carte, le serveur re-vérifie.
// Le réglage (`ia.parametrer`), le journal, les incidents et les documents gérés restent sur le web (D-003).

public struct TacheEtatIa: Decodable, Equatable, Sendable {
    public let code: String
    public let avecModele: Bool
    public let ouverte: Bool
    public init(code: String, avecModele: Bool = false, ouverte: Bool = false) { self.code = code; self.avecModele = avecModele; self.ouverte = ouverte }
}

/// `GET /ia/etat`.
public struct EtatIa: Decodable, Equatable, Sendable {
    public var actif: Bool
    public var modeleBranche: Bool
    public var mention: String
    public var conservationJours: Int
    public var taches: [TacheEtatIa]

    public init(actif: Bool = false, modeleBranche: Bool = false, mention: String = "", conservationJours: Int = 0, taches: [TacheEtatIa] = []) {
        self.actif = actif; self.modeleBranche = modeleBranche; self.mention = mention
        self.conservationJours = conservationJours; self.taches = taches
    }
}

struct DemandeTacheIaBody: Encodable { let texte: String }

/// `POST /ia/taches/{tache}`. `mode` : `avec_modele` ou `sans_modele`.
public struct ReponseTacheIa: Decodable, Equatable, Sendable {
    public let tache: String
    public let mode: String
    public let texte: String
    public let mention: String
    public init(tache: String, mode: String, texte: String, mention: String) { self.tache = tache; self.mode = mode; self.texte = texte; self.mention = mention }
}

/// `GET /ia/consommation` : mon quota du jour (compteurs seulement).
public struct ConsommationIa: Decodable, Equatable, Sendable {
    public let appelsAujourdhui: Int64
    public let quotaJour: Int64
    public let quotaRestant: Int64
    public init(appelsAujourdhui: Int64 = 0, quotaJour: Int64 = 0, quotaRestant: Int64 = 0) {
        self.appelsAujourdhui = appelsAujourdhui; self.quotaJour = quotaJour; self.quotaRestant = quotaRestant
    }
}

struct QuestionDocumentIaBody: Encodable { let question: String }

public struct SourceDocumentIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let extrait: String
    public init(id: String, titre: String, extrait: String = "") { self.id = id; self.titre = titre; self.extrait = extrait }
}

/// `POST /ia/documents/question` : sans source, aucune réponse inventée (`reponse` absente).
public struct ReponseDocumentIa: Decodable, Equatable, Sendable {
    public let reponse: String?
    public let sources: [SourceDocumentIa]
    public let mention: String
    public init(reponse: String?, sources: [SourceDocumentIa], mention: String = "") { self.reponse = reponse; self.sources = sources; self.mention = mention }
}

public struct ConversationIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let eleveId: String?
    public let titre: String
    public let creeLe: String
    public let majLe: String
    /// Date d'effacement automatique.
    public let effacerApres: String
    public init(id: String, eleveId: String? = nil, titre: String = "", creeLe: String = "", majLe: String = "", effacerApres: String = "") {
        self.id = id; self.eleveId = eleveId; self.titre = titre; self.creeLe = creeLe; self.majLe = majLe; self.effacerApres = effacerApres
    }
}

public struct MessageIa: Decodable, Equatable, Identifiable, Sendable {
    public let rang: Int
    public let auteur: String
    public let contenu: String
    public let creeLe: String
    public var id: Int { rang }
    public init(rang: Int, auteur: String, contenu: String, creeLe: String = "") { self.rang = rang; self.auteur = auteur; self.contenu = contenu; self.creeLe = creeLe }
}

/// `GET /ia/conversations/{id}` : relue en base par le serveur.
public struct ConversationCompleteIa: Decodable, Equatable, Sendable {
    public let conversation: ConversationIa
    public let messages: [MessageIa]
    public let mention: String
}

public struct ElementBrouillonIa: Decodable, Equatable, Identifiable, Sendable {
    public let rang: Int
    public let apercu: String
    public let retenu: Bool
    public var id: Int { rang }
    public init(rang: Int, apercu: String = "", retenu: Bool = true) { self.rang = rang; self.apercu = apercu; self.retenu = retenu }
}

/// `GET /ia/brouillons/{id}` : aperçu **rédigé par le serveur**, jamais par le modèle.
public struct BrouillonIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let commandeCode: String
    public let niveau: String
    public var etat: String
    public let apercu: String
    public let expireLe: String
    public var elements: [ElementBrouillonIa]
    public let mention: String
    public init(id: String, commandeCode: String = "", niveau: String = "", etat: String = "propose", apercu: String = "", expireLe: String = "", elements: [ElementBrouillonIa] = [], mention: String = "") {
        self.id = id; self.commandeCode = commandeCode; self.niveau = niveau; self.etat = etat; self.apercu = apercu
        self.expireLe = expireLe; self.elements = elements; self.mention = mention
    }
}

/// `POST /ia/brouillons/{id}/confirmer` : `execute` ou `refuse_reverification` (avec le nouvel aperçu à relire).
public struct IssueConfirmationIa: Decodable, Equatable, Sendable {
    public let issue: String
    public let nouvelApercu: String?
    public init(issue: String, nouvelApercu: String? = nil) { self.issue = issue; self.nouvelApercu = nouvelApercu }
}

struct RetenirElementIaBody: Encodable { let retenu: Bool }

struct PreparerMessageIaBody: Encodable {
    let consigne: String
    let filId: String?
}

/// `POST /ia/assiduite/declaration` : la phrase recopiée ou dictée, ni conservée ni envoyée à un modèle.
struct PhraseAbsenceIaBody: Encodable { let texte: String }

public struct AppelantIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let nom: String
}

public struct CandidatAbsenceIa: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let prenom: String
    public let nom: String
    public let classe: String?
    public let appelants: [AppelantIa]
}

public struct MotifIa: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String
}

/// Proposition lue dans la phrase : la personne complète, puis prépare la carte à confirmer.
public struct PropositionAbsenceIa: Decodable, Equatable, Sendable {
    public let refus: String?
    public let eleves: [CandidatAbsenceIa]
    public let aChoisir: Bool
    public let debut: String?
    public let fin: String?
    public let moment: String
    public let motifs: [MotifIa]
}

public struct ParametreIaBody: Encodable, Equatable, Sendable {
    public let nom: String
    public var uuid: String?
    public var date: String?
    public var code: String?
    public init(nom: String, uuid: String? = nil, date: String? = nil, code: String? = nil) {
        self.nom = nom; self.uuid = uuid; self.date = date; self.code = code
    }
}

public struct PreparerBrouillonIaBody: Encodable, Equatable, Sendable {
    public let commande: String
    public let parametres: [ParametreIaBody]
    public init(commande: String, parametres: [ParametreIaBody]) { self.commande = commande; self.parametres = parametres }
}

/// Réponse de la préparation : la carte à ouvrir.
public struct BrouillonPrepareIa: Decodable, Equatable, Sendable { public let id: String }

/// Demande de carte, ou ce qu'il reste à compléter.
public enum DemandeAbsenceIa: Equatable, Sendable {
    case prete(PreparerBrouillonIaBody)
    case manque(String)
}

public enum AbsenceAnnoncee {
    public static let commande = "assiduite.absence.declarer"
    public static let phraseMax = 1000
    public static let moments = [("journee", "Journée entière"), ("matin", "Matin"), ("apres_midi", "Après-midi")]

    public static func ouverte(_ droits: [Droit]) -> Bool {
        droits.contains { $0.action == "absences.declarer" && $0.portee == "etablissement" }
    }

    public static func refus(_ code: String) -> String {
        switch code {
        case "qualification": return "Justifier ou effacer une absence se fait à l'écran de la vie scolaire, pas par une phrase."
        case "motif": return "L'assistant ne donne pas le motif d'une absence ni d'information de santé."
        default: return "Cette phrase contient des consignes : elle n'est pas traitée."
        }
    }

    public static func libelleEleve(_ e: CandidatAbsenceIa) -> String {
        "\(e.prenom) \(e.nom)" + (e.classe.map { " (\($0))" } ?? "")
    }

    private static func estUnJour(_ s: String) -> Bool {
        s.range(of: #"^\d{4}-\d{2}-\d{2}$"#, options: .regularExpression) != nil
    }

    public static func demande(eleve: String?, appelant: String?, debut: String, fin: String, moment: String, motif: String?) -> DemandeAbsenceIa {
        guard let eleve else { return .manque("Choisissez l'élève.") }
        guard let appelant else { return .manque("Choisissez le responsable qui prévient.") }
        guard estUnJour(debut) else { return .manque("Indiquez le premier jour (AAAA-MM-JJ).") }
        guard estUnJour(fin) else { return .manque("Indiquez le dernier jour (AAAA-MM-JJ).") }
        guard let motif else { return .manque("Choisissez le motif.") }
        if debut != fin && moment != "journee" { return .manque("Une demi-journée ne porte que sur un seul jour.") }
        return .prete(PreparerBrouillonIaBody(commande: commande, parametres: [
            ParametreIaBody(nom: "eleve_id", uuid: eleve), ParametreIaBody(nom: "appelant_id", uuid: appelant),
            ParametreIaBody(nom: "debut", date: debut), ParametreIaBody(nom: "fin", date: fin),
            ParametreIaBody(nom: "moment", code: moment), ParametreIaBody(nom: "motif", code: motif),
        ]))
    }
}

/// `POST /ia/assiduite/appel` : l'appel dicté, lu contre une feuille. Rien n'est écrit.
struct DicterAppelIaBody: Encodable { let appelId: String; let texte: String }

public struct MarqueDicteeIa: Decodable, Equatable, Identifiable, Sendable {
    public let eleveId: String
    public let nom: String
    public let etat: String
    public let minutes: Int?
    public var id: String { eleveId }
    public init(eleveId: String, nom: String, etat: String, minutes: Int? = nil) {
        self.eleveId = eleveId; self.nom = nom; self.etat = etat; self.minutes = minutes
    }
}

public struct PropositionAppelIa: Decodable, Equatable, Sendable {
    public let refus: String?
    public let marques: [MarqueDicteeIa]
    public let ambigus: [String]
    public let aVerifier: Bool
    public let tousPresents: Bool
    public let horsIa: Bool
    public init(refus: String? = nil, marques: [MarqueDicteeIa] = [], ambigus: [String] = [], aVerifier: Bool = false, tousPresents: Bool = false, horsIa: Bool = false) {
        self.refus = refus; self.marques = marques; self.ambigus = ambigus
        self.aVerifier = aVerifier; self.tousPresents = tousPresents; self.horsIa = horsIa
    }
}

public enum AppelDicte {
    public static func libelle(_ m: MarqueDicteeIa) -> String {
        if m.etat == "absent" { return "\(m.nom) : absent" }
        if let n = m.minutes { return "\(m.nom) : retard de \(n) min" }
        return "\(m.nom) : retard, durée à préciser à la main"
    }

    /// Ce qui peut être pointé tel quel : un retard sans durée se saisit à la main.
    public static func applicables(_ p: PropositionAppelIa) -> [MarqueDicteeIa] {
        p.marques.filter { $0.etat == "absent" || $0.minutes != nil }
    }

    /// Ce qu'il reste à faire à la main.
    public static func reste(_ p: PropositionAppelIa) -> [String] {
        var v = p.ambigus.map { "Qui ? \($0) : pointez à la main." }
        if p.aVerifier { v.append("Une partie de la phrase n'est pas claire : relisez la feuille.") }
        if p.horsIa { v.append("Certains élèves ne passent pas par l'assistant : pointez-les à la main.") }
        if p.refus == nil && p.marques.isEmpty && !p.tousPresents { v.append("Aucun élève de la feuille reconnu.") }
        return v
    }
}

/// `POST /ia/messages/preparer` : la carte à ouvrir. **Rien n'est envoyé.**
public struct MessagePrepareIa: Decodable, Equatable, Sendable {
    public let brouillonId: String
    public let apercu: String
    public let mention: String
}

public extension Module {
    static let assistantIa = Module(id: "assistantIa", titre: "Assistant", ordre: 255, symbole: "sparkles")
}

public extension ApiClient {
    func etatIa() async throws -> EtatIa { try await get("/ia/etat") }

    func consommationIa() async throws -> ConsommationIa { try await get("/ia/consommation") }

    func lancerTacheIa(_ tache: String, texte: String, cle: String? = nil) async throws -> ReponseTacheIa {
        try decoder(try await envoyer("POST", "/ia/taches/\(seg(tache))", corps: try Self.encodeur.encode(DemandeTacheIaBody(texte: texte)), cle: cle))
    }

    func questionDocumentIa(_ question: String, cle: String? = nil) async throws -> ReponseDocumentIa {
        try decoder(try await envoyer("POST", "/ia/documents/question", corps: try Self.encodeur.encode(QuestionDocumentIaBody(question: question)), cle: cle))
    }

    func conversationsIa() async throws -> [ConversationIa] { try await get("/ia/conversations") }

    func conversationIa(_ id: String) async throws -> ConversationCompleteIa { try await get("/ia/conversations/\(seg(id))") }

    func effacerConversationIa(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("DELETE", "/ia/conversations/\(seg(id))", corps: nil, cle: cle)
    }

    func brouillonIa(_ id: String) async throws -> BrouillonIa { try await get(AssistantIa.cheminBrouillon(id)) }

    /// Le serveur refuse tout corps sur la confirmation : aucun paramètre n'est envoyé.
    func confirmerBrouillonIa(_ id: String, cle: String? = nil) async throws -> IssueConfirmationIa {
        try decoder(try await envoyer("POST", "\(AssistantIa.cheminBrouillon(id))/confirmer", corps: nil, cle: cle))
    }

    func abandonnerBrouillonIa(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "\(AssistantIa.cheminBrouillon(id))/abandonner", corps: nil, cle: cle)
    }

    func retenirElementIa(_ id: String, rang: Int, retenu: Bool, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "\(AssistantIa.cheminBrouillon(id))/elements/\(rang)/retenir", corps: try Self.encodeur.encode(RetenirElementIaBody(retenu: retenu)), cle: cle)
    }

    /// Ce que l'ENT lit dans la phrase : rien n'est écrit.
    func lireAbsenceIa(_ texte: String) async throws -> PropositionAbsenceIa {
        try decoder(try await envoyer("POST", "/ia/assiduite/declaration", corps: try Self.encodeur.encode(PhraseAbsenceIaBody(texte: texte)), cle: nil))
    }

    /// Ce que l'ENT lit dans l'appel dicté : rien n'est écrit.
    func dicterAppelIa(appelId: String, texte: String) async throws -> PropositionAppelIa {
        try decoder(try await envoyer("POST", "/ia/assiduite/appel", corps: try Self.encodeur.encode(DicterAppelIaBody(appelId: appelId, texte: texte)), cle: nil))
    }

    /// Prépare la carte à confirmer.
    func preparerBrouillonIa(_ b: PreparerBrouillonIaBody, cle: String? = nil) async throws -> BrouillonPrepareIa {
        try decoder(try await envoyer("POST", "/ia/brouillons", corps: try Self.encodeur.encode(b), cle: cle))
    }

    /// Prépare la réponse à un fil de messagerie : une carte de brouillon, **rien n'est envoyé**.
    func preparerMessageIa(filId: String, consigne: String, cle: String? = nil) async throws -> MessagePrepareIa {
        try decoder(try await envoyer("POST", "/ia/messages/preparer", corps: try Self.encodeur.encode(PreparerMessageIaBody(consigne: consigne, filId: filId)), cle: cle))
    }
}

/// Logique d'écran pure (testée hors iOS). Aucune règle métier : le serveur décide.
public enum AssistantIa {
    public static let prefixeChemins = "/ia/"

    /// Longueur maximale du texte confié à l'assistant (`TEXTE_IA_MAX` côté serveur).
    public static let texteMax = 4000

    public static let tacheReformuler = "texte.reformuler"
    public static let tacheQuestion = "document.repondre"
    public static let tacheMessage = "message.preparer"

    public static let declaration = DeclarationModule(.assistantIa) { c in
        c.profil == .personnel && c.aEtablissement("ia.utiliser")
    }

    /// Mention de repli si le serveur n'en renvoie pas : elle ne doit jamais manquer à l'écran.
    public static let mentionParDefaut = "Vous échangez avec un assistant automatique. Vérifiez toujours ce qu'il vous répond avant de l'utiliser."

    public static func mention(_ m: String?) -> String {
        guard let m, !m.trimmingCharacters(in: .whitespaces).isEmpty else { return mentionParDefaut }
        return m
    }

    public static func tacheOuverte(_ e: EtatIa, _ code: String) -> Bool { e.actif && e.taches.contains { $0.code == code && $0.ouverte } }

    public static func resumeEtat(_ e: EtatIa) -> String {
        if !e.actif { return "L'assistant n'est pas activé dans votre établissement." }
        if !e.taches.contains(where: { $0.ouverte }) { return "Aucune fonction n'est ouverte pour votre profil." }
        if !e.modeleBranche { return "Mode sans modèle : seules les fonctions qui n'en ont pas besoin répondent." }
        return "L'assistant est actif. Les échanges ne sont pas conservés au-delà de \(e.conservationJours) jour\(e.conservationJours > 1 ? "s" : "")."
    }

    public static func libelleQuota(_ c: ConsommationIa) -> String {
        if c.quotaJour <= 0 { return "Aucune demande autorisée aujourd'hui." }
        if c.quotaRestant <= 0 { return "Quota du jour atteint (\(c.quotaJour) demandes)." }
        return "Il vous reste \(c.quotaRestant) demande\(c.quotaRestant > 1 ? "s" : "") sur \(c.quotaJour) aujourd'hui."
    }

    public static func libelleMode(_ r: ReponseTacheIa) -> String { r.mode == "avec_modele" ? "Produit par une IA" : "Réponse automatique, sans modèle" }

    /// Texte tapé prêt à envoyer : espaces de bord retirés ; `nil` si vide ou trop long (le serveur refuserait).
    public static func texteValide(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        return (t.isEmpty || t.count > texteMax) ? nil : t
    }

    public static func compteur(_ saisie: String) -> String { "\(saisie.count) / \(texteMax)" }

    public static func resumeQuestion(_ r: ReponseDocumentIa) -> String {
        if r.sources.isEmpty { return "Je n'ai rien trouvé dans les documents de l'établissement." }
        return r.reponse ?? "Documents trouvés (aucune réponse rédigée) :"
    }

    public static func jour(_ iso: String) -> String {
        iso.count >= 10 ? "\(iso.dropFirst(8).prefix(2))/\(iso.dropFirst(5).prefix(2))/\(iso.prefix(4))" : iso
    }

    public static func titreConversation(_ c: ConversationIa) -> String { c.titre.isEmpty ? "Conversation sans titre" : c.titre }

    public static func detailConversation(_ c: ConversationIa) -> String {
        var l: [String] = []
        if !c.majLe.isEmpty { l.append("mise à jour le \(jour(c.majLe))") }
        if !c.effacerApres.isEmpty { l.append("effacée le \(jour(c.effacerApres))") }
        if c.eleveId != nil { l.append("sur un élève") }
        return l.joined(separator: " · ")
    }

    public static func libelleAuteur(_ m: MessageIa) -> String { m.auteur == "assistant" ? "Assistant (IA)" : "Vous" }

    /// Les plus récentes d'abord ; ordre stable (identifiant) à date égale.
    public static func conversationsTriees(_ l: [ConversationIa]) -> [ConversationIa] {
        l.sorted { a, b in a.majLe != b.majLe ? a.majLe > b.majLe : a.id < b.id }
    }

    public static func messagesTries(_ l: [MessageIa]) -> [MessageIa] { l.sorted { $0.rang < $1.rang } }

    /// Un brouillon ne se confirme que s'il est encore ouvert et qu'au moins un élément reste retenu (ou qu'il n'en a aucun).
    public static func confirmable(_ b: BrouillonIa) -> Bool { b.etat == "propose" && (b.elements.isEmpty || b.elements.contains { $0.retenu }) }

    public static func libelleEtatBrouillon(_ b: BrouillonIa) -> String {
        switch b.etat {
        case "propose": return "À confirmer"
        case "confirme": return "Confirmé, en cours d'exécution"
        case "execute": return "Confirmé et exécuté"
        case "refuse_reverification": return "Refusé : la situation a changé"
        case "echec": return "Échec de l'exécution"
        case "abandonne": return "Abandonné"
        case "expire": return "Expiré"
        default: return b.etat
        }
    }

    public static func libelleNiveau(_ n: String) -> String {
        switch n {
        case "N1": return "Niveau 1"
        case "N2": return "Niveau 2"
        case "N3": return "Niveau 3 : confirmation renforcée"
        default: return n
        }
    }

    /// Ce que dit l'écran après une confirmation. `refuse_reverification` : la situation a changé, on relit le nouvel aperçu.
    public static func messageIssue(_ i: IssueConfirmationIa) -> String {
        switch i.issue {
        case "execute": return "Fait. L'action a été exécutée sous votre nom."
        case "refuse_reverification": return "La situation a changé depuis la préparation : rien n'a été exécuté. Relisez le nouvel aperçu."
        default: return "Résultat inattendu : rien n'a été exécuté."
        }
    }

    public static func intentionConfirmation(_ id: String) -> String { "ia-confirme:\(id)" }
    public static func intentionAbandon(_ id: String) -> String { "ia-abandon:\(id)" }
    public static func intentionEfface(_ id: String) -> String { "ia-efface:\(id)" }
    public static func intentionElement(_ id: String, _ rang: Int) -> String { "ia-element:\(id):\(rang)" }
    public static func intentionMessage(_ filId: String, _ consigne: String) -> String { "ia-message:\(filId):\(consigne.hashValue)" }

    static func cheminBrouillon(_ id: String) -> String { "/ia/brouillons/\(seg(id))" }
}
