import Foundation

// Fils de classe et de délégués (socle 16, M8b) ; miroir de `FilsClasse.kt`.
// Sources : `ent-api/src/messagerie_classes.rs` (préfixe `/messagerie/classes`) et `ent-db/src/msg_groupes.rs`.
// Personnel et élèves ; les familles n'y ont aucun chemin. Le serveur juge chaque geste ; rien n'est gardé hors ligne.

/// `nature` : `classe` ou `delegues`.
public struct FcFil: Decodable, Identifiable, Hashable, Sendable {
    public let id: String
    public let nature: String
    public let titre: String
    public let classe: String
    public let animateur: String
    public let dernierMessageLe: String
    public let extrait: String?
    public let nonLus: Int
    public let muet: Bool
    public let quitte: Bool
    public let reponsesOuvertes: Bool
    public let clos: Bool
    /// Signalements à traiter (0 pour un élève).
    public let signalements: Int
}

public struct FcParticipant: Decodable, Sendable {
    public let nom: String
    public let eleve: Bool
    public let animateur: Bool
}

public struct FcDetail: Decodable, Sendable {
    public let fil: FcFil
    public let participants: [FcParticipant]
    public let peutModerer: Bool
    public let peutEcrire: Bool
    public let peutQuitter: Bool
    public let raisonLectureSeule: String?
    public let mention: String
}

public struct FcMessage: Decodable, Identifiable, Sendable {
    public let id: String
    public let auteur: String
    public let auteurEleve: Bool
    /// Vide si le message a été retiré ; un adulte garde le texte d'un message signalé.
    public let corps: String
    public let creeLe: String
    public let retire: Bool
    public let deMoi: Bool
    public let signalements: [String]
}

public struct FcClasse: Decodable, Identifiable, Sendable {
    public let classeId: String
    public let libelle: String
    public let delegues: Int
    public let filClasseId: String?
    public let filDeleguesId: String?
    public var id: String { classeId }
}

public struct FcOuvrirBody: Encodable, Equatable, Sendable {
    public let classeId: String
    public let nature: String
    public let titre: String
    public let message: String
    public init(classeId: String, nature: String, titre: String, message: String) {
        self.classeId = classeId; self.nature = nature; self.titre = titre; self.message = message
    }
}

/// `id` : choisi par l'appli, pour réessayer sans doublon.
public struct FcNouveauMessage: Encodable, Equatable, Sendable {
    public let id: String
    public let corps: String
    public init(id: String, corps: String) { self.id = id; self.corps = corps }
}

public struct FcCree: Decodable, Sendable { public let id: String }

struct FcSourdineBody: Encodable { let muet: Bool }
struct FcPresenceBody: Encodable { let quitte: Bool }
struct FcReponsesBody: Encodable { let ouvertes: Bool }
struct FcSignalementBody: Encodable { let motif: String }

public enum FilsClasse {
    public static let declaration = DeclarationModule(.filsClasse) { $0.profil == .personnel || $0.profil == .eleve }

    public static let corpsMax = 4_000
    public static let rafraichirSecondes: UInt64 = 10
    public static let messageCoupure = "La connexion a échoué : le message n'est peut-être pas parti. Renvoyez-le sans le modifier : il ne sera pas envoyé deux fois."

    public static let motifs: [(code: String, libelle: String)] = [
        ("moquerie", "Moquerie"), ("insulte", "Insulte"), ("menace", "Menace"),
        ("contenu_choquant", "Contenu choquant"), ("autre", "Autre chose"),
    ]

    public static func libelleMotif(_ code: String) -> String { motifs.first { $0.code == code }?.libelle ?? "Autre chose" }

    public static func libelleNature(_ nature: String) -> String { nature == "delegues" ? "Délégués" : "Classe" }

    public static func detailFil(_ f: FcFil) -> String {
        [
            "\(libelleNature(f.nature)) \(f.classe)",
            f.clos ? "Clos" : nil,
            f.quitte ? "Quitté" : nil,
            f.signalements > 0 ? "\(f.signalements) signalement(s) à traiter" : nil,
            f.muet ? "En sourdine" : nil,
            f.extrait,
        ].compactMap { $0 }.joined(separator: " · ")
    }

    /// Texte d'un message : « retiré » pour tous ; ses mots restent lisibles des adultes s'il a été signalé.
    public static func texte(_ m: FcMessage) -> String {
        guard m.retire else { return m.corps }
        return m.corps.isEmpty ? "Message retiré." : "Message retiré ; il disait : \(m.corps)"
    }

    public static func erreurMessage(_ saisie: String) -> String? {
        let t = saisie.trimmingCharacters(in: .whitespacesAndNewlines)
        if t.isEmpty { return "Écrivez votre message." }
        if t.unicodeScalars.count > corpsMax { return "Message de \(corpsMax) caractères au plus." }
        return nil
    }

    /// Même texte dans le même fil : même clé tant que l'issue est incertaine.
    public static func intentionEnvoi(fil: String, corps: String) -> String {
        "fil-classe-envoi:\(fil):\(corps.trimmingCharacters(in: .whitespacesAndNewlines))"
    }
}

public extension Module {
    static let filsClasse = Module(id: "filsClasse", titre: "Fils de classe", ordre: 84, symbole: "person.3.sequence")
}

private let fc = "/messagerie/classes"

public extension ApiClient {
    func fcFils() async throws -> [FcFil] { try await get(fc) }

    func fcOuvrables() async throws -> [FcClasse] { try await get("\(fc)/ouvrables") }

    func fcOuvrir(_ corps: FcOuvrirBody, cle: String? = nil) async throws -> FcCree {
        try decoder(try await envoyer("POST", fc, corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func fcDetail(_ id: String) async throws -> FcDetail { try await get("\(fc)/\(seg(id))") }

    func fcMessages(_ id: String) async throws -> [FcMessage] { try await get("\(fc)/\(seg(id))/messages") }

    func fcEcrire(_ id: String, _ corps: FcNouveauMessage, cle: String? = nil) async throws -> FcCree {
        try decoder(try await envoyer("POST", "\(fc)/\(seg(id))/messages", corps: try Self.encodeur.encode(corps), cle: cle))
    }

    func fcMarquerLu(_ id: String) async throws {
        _ = try await envoyer("POST", "\(fc)/\(seg(id))/lu", corps: nil)
    }

    func fcSourdine(_ id: String, muet: Bool) async throws {
        _ = try await envoyer("PUT", "\(fc)/\(seg(id))/sourdine", corps: try Self.encodeur.encode(FcSourdineBody(muet: muet)))
    }

    func fcPresence(_ id: String, quitte: Bool) async throws {
        _ = try await envoyer("PUT", "\(fc)/\(seg(id))/presence", corps: try Self.encodeur.encode(FcPresenceBody(quitte: quitte)))
    }

    func fcReponses(_ id: String, ouvertes: Bool) async throws {
        _ = try await envoyer("PUT", "\(fc)/\(seg(id))/reponses", corps: try Self.encodeur.encode(FcReponsesBody(ouvertes: ouvertes)))
    }

    func fcClore(_ id: String) async throws {
        _ = try await envoyer("POST", "\(fc)/\(seg(id))/cloture", corps: nil)
    }

    func fcRetirer(_ messageId: String) async throws {
        _ = try await envoyer("DELETE", "\(fc)/messages/\(seg(messageId))", corps: nil)
    }

    func fcSignaler(_ messageId: String, motif: String) async throws {
        _ = try await envoyer("POST", "\(fc)/messages/\(seg(messageId))/signalement", corps: try Self.encodeur.encode(FcSignalementBody(motif: motif)))
    }

    func fcClasserSignalements(_ messageId: String) async throws {
        _ = try await envoyer("DELETE", "\(fc)/messages/\(seg(messageId))/signalement", corps: nil)
    }
}
