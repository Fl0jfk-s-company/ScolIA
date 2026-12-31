import Foundation

// Suivi d'une conversation (socle 16) : lecture, prise en charge, relance, clôture, « c'est réglé ».
// Mêmes routes que le web (`ent-web-api/src/messagerie_suite_a.rs`). Le serveur décide de ce que chacun voit et peut faire.

public struct RedirectionAbsence: Codable, Sendable {
    public let absent: String
    public let jusquAu: String
    public let vers: String
}

public struct SuiviFil: Codable, Sendable {
    public let etat: String
    public let peutClore: Bool
    public let peutDireRegle: Bool
    public let peutRelancer: Bool
    public let relanceeLe: String?
    public let redirections: [RedirectionAbsence]
}

public struct LectureParticipant: Codable, Sendable {
    public let libelle: String
    public let luDepuis: String?
    public let nonLuApres3Jours: Bool
}

public struct LectureMessage: Codable, Sendable {
    public let messageId: String
    public let lu: Bool
    public let luPar: String?
}

public struct PriseEnCharge: Codable, Sendable {
    public let libelle: String
    public let prisPar: String?
}

public struct DisponibiliteFil: Codable, Sendable {
    public let libelle: String?
}

public struct LectureFil: Codable, Sendable {
    public let messages: [LectureMessage]
    public let participants: [LectureParticipant]
    public let priseEnCharge: PriseEnCharge?
    public let disponibilite: DisponibiliteFil?
}

/// Phrases affichées sous la conversation (mêmes mots sur les deux applis).
public func phrasesSuivi(_ suivi: SuiviFil, _ lecture: LectureFil?) -> [String] {
    var phrases: [String] = []
    for r in suivi.redirections {
        let p = r.jusquAu.split(separator: "-")
        let date = p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : r.jusquAu
        phrases.append("\(r.absent) est absent(e) jusqu'au \(date) : \(r.vers) reçoit les messages.")
    }
    guard let l = lecture else { return phrases }
    if let p = l.priseEnCharge { phrases.append(p.libelle + (p.prisPar.map { " (\($0))" } ?? "")) }
    if let d = l.disponibilite?.libelle { phrases.append(d) }
    if let m = l.messages.last {
        phrases.append(m.lu ? "Votre dernier message a été lu" + (m.luPar.map { " par \($0)" } ?? "") + "."
                            : "Votre dernier message n'a pas encore été lu.")
    }
    for p in l.participants {
        let etat = p.nonLuApres3Jours ? "pas lu depuis plus de 3 jours" : (p.luDepuis != nil ? "a lu" : "n'a pas encore lu")
        phrases.append("\(p.libelle) : \(etat)")
    }
    return phrases
}

public extension ApiClient {
    func suiviFil(_ filId: String) async throws -> SuiviFil {
        try await get("/messagerie/fils/\(seg(filId))/suivi")
    }

    func lectureFil(_ filId: String) async throws -> LectureFil {
        try await get("/messages/fils/\(seg(filId))/lecture")
    }

    func relancerFil(_ filId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/fils/\(seg(filId))/relance", corps: Data("{}".utf8), cle: cle)
    }

    func cloreFil(_ filId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/fils/\(seg(filId))/clore", corps: Data("{}".utf8), cle: cle)
    }

    func direFilRegle(_ filId: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/messagerie/fils/\(seg(filId))/regle", corps: Data("{}".utf8), cle: cle)
    }
}
