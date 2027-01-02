import Foundation

// « À faire » (socle 29, lots P2 à P4), miroir de `AFaire.kt`. Routes `GET /afaire`, `POST /afaire/{id}/apercu` puis `/executer`
// (deux gestes, confirmation explicite), `GET /afaire/files` et `/files/{code}`, `POST /afaire/{id}/prendre` et `/relacher`.
// Le serveur décide de tout (titres neutres, tri, droits). Aucun cache hors ligne.

public struct ActionAFaire: Decodable, Equatable, Sendable {
    public let type: String?
    public let libelle: String?
    public let lien: String?
}

public struct TacheAFaire: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let nature: String?
    public let titre: String?
    public let elevePrenom: String?
    public let priorite: String?
    public let etat: String?
    public let echeanceLe: String?
    public let nouveau: Bool?
    public let action: ActionAFaire?
}

public struct AFaireListe: Decodable, Equatable, Sendable {
    public let taches: [TacheAFaire]?
    public let compteur: Int?
    public let mention: String?
    public init(taches: [TacheAFaire]? = [], compteur: Int? = 0, mention: String? = nil) {
        self.taches = taches; self.compteur = compteur; self.mention = mention
    }
}

public struct ChampAction: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String?
    public let obligatoire: Bool?
    public let choix: [String]?
}

public struct ApercuAFaire: Decodable, Equatable, Sendable {
    public let tacheId: String
    public let texte: String?
    public let champs: [ChampAction]?
    public init(tacheId: String, texte: String? = nil, champs: [ChampAction]? = []) { self.tacheId = tacheId; self.texte = texte; self.champs = champs }
}

public struct ExecutionAFaire: Encodable, Equatable, Sendable {
    public let confirme: Bool
    public let motif: String?
    public let decision: String?
}

public struct ResultatAFaire: Decodable, Equatable, Sendable {
    public let fait: Bool?
    public let message: String?
}

public struct TuileFile: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String?
    public let ouvertes: Int?
    public let enRetard: Int?
    public let prisesParMoi: Int?
    public let prisesParAutres: Int?
}

public struct MesFilesAFaire: Decodable, Equatable, Sendable { public let tuiles: [TuileFile]? }

public struct PriseFile: Decodable, Equatable, Sendable {
    public let parMoi: Bool?
    public let par: String?
    public let niveau: String?
}

public struct TacheFile: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let titre: String?
    public let elevePrenom: String?
    public let priorite: String?
    public let etat: String?
    public let echeanceLe: String?
    public let prises: [PriseFile]?
    public let preparePar: String?
}

public struct FileAFaire: Decodable, Equatable, Sendable {
    public let code: String
    public let libelle: String?
    public let taches: [TacheFile]?
}

struct CorpsPriseAFaire: Encodable { let niveau: String }

/// Logique d'écran pure (testée hors iOS). Le serveur juge ; l'appli affiche et envoie les deux gestes.
public enum AFaire {
    public static let chemin = "/afaire"
    public static let naturePiece = "doc.deposer"
    public static let mentionVide = "Rien à faire pour le moment."

    public static func libellePriorite(_ p: String?) -> String {
        switch p { case "bloquante": return "Bloquant"; case "due": return "À rendre"; case "information": return "Pour information"; default: return "À faire" }
    }

    public static func echeance(_ iso: String?) -> String? {
        let p = (iso ?? "").prefix(10).split(separator: "-")
        return p.count == 3 ? "\(p[2])/\(p[1])/\(p[0])" : nil
    }

    public static func detail(_ t: TacheAFaire) -> String {
        var r = [libellePriorite(t.priorite)]
        if let p = t.elevePrenom, !p.trimmingCharacters(in: .whitespaces).isEmpty { r.append(p) }
        if let e = echeance(t.echeanceLe) { r.append("avant le \(e)") }
        if t.nouveau == true { r.append("nouveau") }
        if t.etat == "en_attente" { r.append("en attente") }
        return r.joined(separator: " · ")
    }

    public static func resume(_ l: AFaireListe) -> String {
        switch l.compteur ?? 0 { case 0: return mentionVide; case 1: return "1 chose à faire"; case let n: return "\(n) choses à faire" }
    }

    public static func estCarte(_ t: TacheAFaire) -> Bool { t.action?.type == "carte" }

    public static func libelleLien(_ t: TacheAFaire) -> String? {
        guard let a = t.action, a.type == "lien", let l = a.libelle, !l.isEmpty else { return nil }
        return l
    }

    /// Un champ obligatoire à choix fermés doit être choisi (dans la liste) ; un champ libre obligatoire doit être rempli.
    public static func peutConfirmer(_ a: ApercuAFaire, decision: String?, motif: String) -> Bool {
        (a.champs ?? []).allSatisfy { c in
            guard c.obligatoire == true else { return true }
            if let ch = c.choix, !ch.isEmpty { return decision.map(ch.contains) ?? false }
            return !motif.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty
        }
    }

    public static func execution(_ a: ApercuAFaire, decision: String?, motif: String) -> ExecutionAFaire {
        let champs = a.champs ?? []
        let m = motif.trimmingCharacters(in: .whitespacesAndNewlines)
        let libre = champs.contains { ($0.choix ?? []).isEmpty }
        let choix = champs.contains { !($0.choix ?? []).isEmpty }
        return ExecutionAFaire(confirme: true, motif: (!m.isEmpty && libre) ? m : nil, decision: choix ? decision : nil)
    }

    public static func resumeTuile(_ t: TuileFile) -> String {
        var r = [(t.ouvertes ?? 0) == 1 ? "1 ouverte" : "\(t.ouvertes ?? 0) ouvertes"]
        if let e = t.enRetard, e > 0 { r.append("\(e) en retard") }
        if (t.prisesParMoi ?? 0) > 0 { r.append("\(t.prisesParMoi ?? 0) pour moi") }
        if (t.prisesParAutres ?? 0) > 0 { r.append("\(t.prisesParAutres ?? 0) chez un collègue") }
        return r.joined(separator: " · ")
    }

    public static func prise(_ t: TacheFile) -> String {
        let ps = t.prises ?? []
        let p = ps.first { $0.niveau == "decider" } ?? ps.first
        var r = [p == nil ? "Personne" : (p?.parMoi == true ? "Vous" : (p?.par ?? ""))]
        if let pp = t.preparePar, !pp.isEmpty { r.append("préparée par \(pp)") }
        return r.joined(separator: " · ")
    }

    public static func prisParMoi(_ t: TacheFile) -> Bool { (t.prises ?? []).contains { $0.parMoi == true } }
    public static func peutPrendre(_ t: TacheFile) -> Bool { t.etat == "ouverte" && (t.prises ?? []).isEmpty }
    public static func peutRelacher(_ t: TacheFile) -> Bool { prisParMoi(t) }

    public static func detailFile(_ t: TacheFile) -> String {
        var r = [libellePriorite(t.priorite)]
        if let p = t.elevePrenom, !p.isEmpty { r.append(p) }
        if let e = echeance(t.echeanceLe) { r.append("avant le \(e)") }
        r.append(prise(t))
        return r.joined(separator: " · ")
    }
}

public extension ApiClient {
    func aFaire() async throws -> AFaireListe { try await get(AFaire.chemin) }
    /// `POST /afaire/{id}/apercu` : ce qui va se passer, avant tout geste. Ne modifie rien.
    func apercuAFaire(_ id: String) async throws -> ApercuAFaire {
        try decoder(try await envoyer("POST", "\(AFaire.chemin)/\(seg(id))/apercu", corps: Data("{}".utf8)))
    }
    /// `POST /afaire/{id}/executer` : confirmation explicite ; `cle` rejouée par l'appelant en cas de doute.
    func executerAFaire(_ id: String, _ corps: ExecutionAFaire, cle: String? = nil) async throws -> ResultatAFaire {
        try decoder(try await envoyer("POST", "\(AFaire.chemin)/\(seg(id))/executer", corps: try Self.encodeur.encode(corps), cle: cle))
    }
    func mesFilesAFaire() async throws -> MesFilesAFaire { try await get("\(AFaire.chemin)/files") }
    func fileAFaire(_ code: String) async throws -> FileAFaire { try await get("\(AFaire.chemin)/files/\(seg(code))") }
    /// `POST /afaire/{id}/prendre` : la première prise gagne (409 pour la seconde). Réponse sans corps (204).
    func prendreAFaire(_ id: String, niveau: String = "decider", cle: String? = nil) async throws {
        _ = try await envoyer("POST", "\(AFaire.chemin)/\(seg(id))/prendre", corps: try Self.encodeur.encode(CorpsPriseAFaire(niveau: niveau)), cle: cle)
    }
    func relacherAFaire(_ id: String, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "\(AFaire.chemin)/\(seg(id))/relacher", corps: Data("{}".utf8), cle: cle)
    }
}

extension Module {
    /// À faire (socle 29) : les démarches de la personne et, pour le personnel, ses files. Tous les profils.
    public static let aFaire = Module(id: "aFaire", titre: "À faire", ordre: 196, symbole: "checklist")
}

extension DeclarationModule {
    public static let aFaire = DeclarationModule(.aFaire) { _ in true }
}
