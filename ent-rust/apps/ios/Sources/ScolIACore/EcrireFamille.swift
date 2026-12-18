import Foundation

// Écrire à la famille d'un élève, côté personnel (socle 16, lots M0b et M2 ; MQ-120, MB6c), miroir de `EcrireFamille.kt`.
// Sources : `ent-api/src/messagerie_m2_m4.rs` (`GET /messagerie/eleves/{id}/destinataires`), `ent-api/src/routes.rs`
// (`POST /messages/fils`), `ent-db/src/msg_m2.rs` (`ApercuDestinataires`), `msg_matrice.rs` (`Decision`, `Refus`). Le personnel
// choisit l'élève ; **le logiciel calcule les destinataires** (matrice, un fil par foyer, exclusions jamais nommées). L'appli
// montre l'aperçu avant d'écrire et demande une confirmation nominative ; le serveur juge de nouveau à l'envoi. Jamais en cache.

public struct DestinataireApercu: Decodable, Equatable, Sendable {
    public let nomAffiche: String
    public let lien: String
    public let raison: String
    public init(nomAffiche: String, lien: String = "", raison: String = "") { self.nomAffiche = nomAffiche; self.lien = lien; self.raison = raison }
    enum CodingKeys: String, CodingKey { case nomAffiche, lien, raison }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        nomAffiche = try c.decode(String.self, forKey: .nomAffiche)
        lien = try c.decodeIfPresent(String.self, forKey: .lien) ?? ""
        raison = try c.decodeIfPresent(String.self, forKey: .raison) ?? ""
    }
}

/// Un fil sera créé par foyer.
public struct ConversationApercu: Decodable, Equatable, Sendable {
    public let numero: Int
    public let destinataires: [DestinataireApercu]
    public init(numero: Int = 1, destinataires: [DestinataireApercu] = []) { self.numero = numero; self.destinataires = destinataires }
    enum CodingKeys: String, CodingKey { case numero, destinataires }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        numero = try c.decodeIfPresent(Int.self, forKey: .numero) ?? 1
        destinataires = try c.decodeIfPresent([DestinataireApercu].self, forKey: .destinataires) ?? []
    }
}

/// `decision` est l'énumération du serveur sérialisée telle quelle (`{"Permis":…}` ou `{"Refuse":…}`) : l'appli ne lit que
/// **permis ou non**, jamais la cause (R-M6).
public struct DecisionApercu: Decodable, Equatable, Sendable {
    public let permis: Bool
    public init(permis: Bool) { self.permis = permis }
    private struct Cle: CodingKey {
        var stringValue: String
        var intValue: Int? { nil }
        init?(stringValue: String) { self.stringValue = stringValue }
        init?(intValue: Int) { nil }
    }
    public init(from d: Decoder) throws {
        if let c = try? d.container(keyedBy: Cle.self), let k = Cle(stringValue: "Permis") { permis = c.contains(k) } else { permis = false }
    }
}

public struct ApercuDestinataires: Decodable, Equatable, Sendable {
    public let eleveId: String
    public let decision: DecisionApercu
    public let destinataireEstLEleve: Bool
    public let conversations: [ConversationApercu]
    public let exclus: Int
    public init(eleveId: String, decision: DecisionApercu, destinataireEstLEleve: Bool = false, conversations: [ConversationApercu] = [], exclus: Int = 0) {
        self.eleveId = eleveId; self.decision = decision; self.destinataireEstLEleve = destinataireEstLEleve
        self.conversations = conversations; self.exclus = exclus
    }
    enum CodingKeys: String, CodingKey { case eleveId, decision, destinataireEstLEleve, conversations, exclus }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        decision = (try? c.decode(DecisionApercu.self, forKey: .decision)) ?? DecisionApercu(permis: false)
        destinataireEstLEleve = try c.decodeIfPresent(Bool.self, forKey: .destinataireEstLEleve) ?? false
        conversations = try c.decodeIfPresent([ConversationApercu].self, forKey: .conversations) ?? []
        exclus = try c.decodeIfPresent(Int.self, forKey: .exclus) ?? 0
    }
}

/// Corps de `POST /messages/fils` ; `urgence_motif` (direction, plage calme) n'est jamais envoyé depuis le mobile.
public struct NouveauFilBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let sujet: String
    public let message: String
}

/// 201 : le fil ouvert et, pour un élève à plusieurs foyers, les autres fils créés. Le reste de la réponse n'est pas lu.
public struct FilOuvert: Decodable, Sendable {
    public let fil: MsgFil
    public let autresFils: [String]
    public let remisePrevueLe: String?
    enum CodingKeys: String, CodingKey { case fil, autresFils, remisePrevueLe }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        fil = try c.decode(MsgFil.self, forKey: .fil)
        autresFils = try c.decodeIfPresent([String].self, forKey: .autresFils) ?? []
        remisePrevueLe = try c.decodeIfPresent(String.self, forKey: .remisePrevueLe)
    }
    public init(fil: MsgFil, autresFils: [String] = [], remisePrevueLe: String? = nil) {
        self.fil = fil; self.autresFils = autresFils; self.remisePrevueLe = remisePrevueLe
    }
}

public enum EcrireFamille {
    public static let maxSujet = 200
    public static let maxMessage = 20_000

    /// Aucune lecture ni écriture ne passe par le cache hors ligne.
    public static let prefixeChemins = "/messagerie/"

    public static let messageCoupure = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier (il ne sera pas envoyé deux fois) ou vérifiez dans vos messages."
    public static let refus = "Vous ne pouvez pas écrire à la famille de cet élève."

    public static func net(_ s: String) -> String {
        s.replacingOccurrences(of: "\r\n", with: "\n").replacingOccurrences(of: "\r", with: "\n").trimmingCharacters(in: .whitespacesAndNewlines)
    }

    private static func longueur(_ s: String) -> Int { s.unicodeScalars.count }

    public static func permis(_ a: ApercuDestinataires) -> Bool { a.decision.permis && !a.conversations.isEmpty }

    public static func nbDestinataires(_ a: ApercuDestinataires) -> Int { a.conversations.reduce(0) { $0 + $1.destinataires.count } }

    /// « Foyer 1 : Mme Durand (mère), M. Durand (père) » ; un seul foyer : sans numéro.
    public static func lignesDestinataires(_ a: ApercuDestinataires) -> [String] {
        a.conversations.map { c in
            let noms = c.destinataires.map { d -> String in
                let l = d.lien.trimmingCharacters(in: .whitespaces)
                return l.isEmpty ? d.nomAffiche : "\(d.nomAffiche) (\(l))"
            }.joined(separator: ", ")
            return a.conversations.count > 1 ? "Foyer \(c.numero) : \(noms)" : noms
        }
    }

    public static func resume(_ a: ApercuDestinataires, prenomEleve: String) -> String {
        if !permis(a) { return refus }
        if a.destinataireEstLEleve { return "Élève majeur : votre message sera adressé à \(prenomEleve) lui-même." }
        if a.conversations.count > 1 { return "\(a.conversations.count) conversations seront ouvertes, une par foyer." }
        return "Une conversation sera ouverte avec la famille de \(prenomEleve)."
    }

    /// Les exclusions sont agrégées, sans nom ni cause.
    public static func mentionExclus(_ a: ApercuDestinataires) -> String? {
        a.exclus > 0 ? "\(a.exclus) responsable\(a.exclus > 1 ? "s" : "") ne recevr\(a.exclus > 1 ? "ont" : "a") pas ce message." : nil
    }

    public static func erreur(_ sujet: String, _ message: String) -> String? {
        let s = net(sujet)
        if s.isEmpty { return "Donnez un objet à votre message." }
        if longueur(s) > maxSujet { return "Objet de \(maxSujet) caractères au plus." }
        let m = net(message)
        if m.isEmpty { return "Écrivez votre message." }
        if longueur(m) > maxMessage { return "Message de \(maxMessage) caractères au plus." }
        return nil
    }

    public static func corps(eleveId: String, sujet: String, message: String) -> NouveauFilBody {
        NouveauFilBody(eleveId: eleveId, sujet: net(sujet), message: net(message))
    }

    /// Même élève, même texte : même clé tant que l'issue est incertaine (aucun message en double).
    public static func intention(_ c: NouveauFilBody) -> String { "ecrire-famille:\(c.eleveId):\(c.sujet)\u{1F}\(c.message)" }

    public static func libelleEnvoye(_ r: FilOuvert) -> String {
        let n = 1 + r.autresFils.count
        let base = n == 1 ? "Votre message est envoyé." : "Votre message est envoyé dans \(n) conversations (une par foyer)."
        return r.remisePrevueLe != nil ? base + " Il sera remis aux familles à la fin de la plage calme." : base
    }
}

public extension ApiClient {
    func apercuDestinataires(_ eleveId: String) async throws -> ApercuDestinataires {
        try await get("/messagerie/eleves/\(seg(eleveId))/destinataires")
    }

    /// `cle` : même clé pour le même message tant que l'issue est incertaine (voir `ClesIntention`).
    func ecrireALaFamille(_ corps: NouveauFilBody, cle: String? = nil) async throws -> FilOuvert {
        try decoder(try await envoyer("POST", "/messages/fils", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

// MARK: - Module (registre)

extension Module {
    /// Écrire à la famille d'un élève (socle 16) : le logiciel calcule les destinataires (matrice), un fil par foyer. Personnel.
    public static let ecrireFamille = Module(id: "ecrireFamille", titre: "Écrire à une famille", ordre: 220, symbole: "square.and.pencil.circle")
}

extension DeclarationModule {
    public static let ecrireFamille = DeclarationModule(.ecrireFamille) { $0.profil == .personnel && $0.a("messagerie.eleve") && $0.a("eleves.annuaire") }
}
