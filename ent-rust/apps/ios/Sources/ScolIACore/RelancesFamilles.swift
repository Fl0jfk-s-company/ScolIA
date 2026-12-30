import Foundation

// Familles sans réponse et contacts tracés, côté vie scolaire (socle 12, AS5 mobile), miroir de `RelancesFamilles.kt`. Sources :
// `ent-db/src/assiduite_as5.rs`, `ent-api/src/assiduite_familles.rs` (`GET /assiduite/relances/sans-reponse`,
// `POST /assiduite/contacts`). Droit `assiduite.suivre` (établissement). La note interne n'est jamais visible de la famille ni du
// professeur (R-AS22). Courriers sur le web. Le nom vient de la fiche allégée ; sans droit, la ligne reste « Élève ».

public struct EpisodeSansReponse: Decodable, Equatable, Sendable {
    public let absenceId: String
    public let eleveId: String
    public let jourDebut: String
    public let jourFin: String
    public let derniereEtape: String
    public let courrierEnCours: Bool
    public init(absenceId: String, eleveId: String, jourDebut: String, jourFin: String, derniereEtape: String = "", courrierEnCours: Bool = false) {
        self.absenceId = absenceId; self.eleveId = eleveId; self.jourDebut = jourDebut; self.jourFin = jourFin
        self.derniereEtape = derniereEtape; self.courrierEnCours = courrierEnCours
    }
    enum CodingKeys: String, CodingKey { case absenceId, eleveId, jourDebut, jourFin, derniereEtape, courrierEnCours }
    public init(from d: Decoder) throws {
        let c = try d.container(keyedBy: CodingKeys.self)
        absenceId = try c.decode(String.self, forKey: .absenceId)
        eleveId = try c.decode(String.self, forKey: .eleveId)
        jourDebut = try c.decode(String.self, forKey: .jourDebut)
        jourFin = try c.decode(String.self, forKey: .jourFin)
        derniereEtape = try c.decodeIfPresent(String.self, forKey: .derniereEtape) ?? ""
        courrierEnCours = try c.decodeIfPresent(Bool.self, forKey: .courrierEnCours) ?? false
    }
}

/// Un épisode et le nom de l'élève (ou « Élève » quand la fiche n'est pas lisible).
public struct LigneSansReponse: Equatable, Identifiable, Sendable {
    public let episode: EpisodeSansReponse
    public let nom: String
    public var id: String { episode.absenceId }
}

public struct TracerContactBody: Encodable, Equatable, Sendable {
    public let eleveId: String
    public let absenceId: String?
    public let canal: String
    public let sens: String
    public let issue: String
    public let note: String?
}

public struct ContactTrace: Decodable, Equatable, Sendable { public let id: String }

public struct ChoixContact: Identifiable, Equatable, Sendable {
    public let code: String
    public let libelle: String
    public var id: String { code }
    init(_ code: String, _ libelle: String) { self.code = code; self.libelle = libelle }
}

public enum RelancesFamilles {
    public static let noteMax = 300

    public static let canaux: [ChoixContact] = [
        ChoixContact("telephone", "Téléphone"), ChoixContact("sms", "SMS"), ChoixContact("courriel", "Courriel"),
        ChoixContact("rencontre", "Rencontre"), ChoixContact("courrier", "Courrier"),
    ]

    public static let issues: [ChoixContact] = [
        ChoixContact("joint", "Famille jointe"), ChoixContact("message_laisse", "Message laissé"), ChoixContact("ne_repond_pas", "Ne répond pas"),
        ChoixContact("numero_faux", "Numéro faux"), ChoixContact("envoye", "Envoyé"), ChoixContact("rencontre_faite", "Rencontre faite"),
    ]

    public static func libelleCanal(_ c: String) -> String { canaux.first { $0.code == c }?.libelle ?? c }
    public static func libelleIssue(_ i: String) -> String { issues.first { $0.code == i }?.libelle ?? i }

    private static func date(_ j: String) -> String { j.prefix(10).split(separator: "-").reversed().joined(separator: "/") }

    public static func periode(_ e: EpisodeSansReponse) -> String {
        e.jourDebut == e.jourFin ? "Le \(date(e.jourDebut))" : "Du \(date(e.jourDebut)) au \(date(e.jourFin))"
    }

    public static func libelleEtape(_ e: String) -> String {
        switch e {
        case "": return "Aucune relance"
        case "sans_reponse": return "Sans réponse"
        case "proposition_sans_motif": return "Proposée « sans motif »"
        default:
            let t = e.replacingOccurrences(of: "_", with: " ")
            return t.prefix(1).uppercased() + t.dropFirst()
        }
    }

    public static func detail(_ e: EpisodeSansReponse) -> String {
        var s = "\(periode(e)) · \(libelleEtape(e.derniereEtape))"
        if e.courrierEnCours { s += " · courrier en cours" }
        return s
    }

    /// Les absences les plus anciennes d'abord (ordre stable à égalité).
    public static func ordonner(_ l: [LigneSansReponse]) -> [LigneSansReponse] {
        l.enumerated().sorted { a, b in
            a.element.episode.jourDebut != b.element.episode.jourDebut ? a.element.episode.jourDebut < b.element.episode.jourDebut : a.offset < b.offset
        }.map(\.element)
    }

    public static func erreurNote(_ note: String) -> String? {
        note.trimmingCharacters(in: .whitespacesAndNewlines).count > noteMax ? "La note est trop longue." : nil
    }

    public static func corps(_ e: EpisodeSansReponse, canal: String, issue: String, note: String) -> TracerContactBody {
        let n = note.trimmingCharacters(in: .whitespacesAndNewlines)
        return TracerContactBody(eleveId: e.eleveId, absenceId: e.absenceId, canal: canal, sens: "sortant", issue: issue, note: n.isEmpty ? nil : n)
    }
}

public extension ApiClient {
    func episodesSansReponse() async throws -> [EpisodeSansReponse] { try await get("/assiduite/relances/sans-reponse") }

    /// Épisodes avec le nom de l'élève ; une fiche illisible ne bloque rien.
    func lignesSansReponse() async throws -> [LigneSansReponse] {
        var r: [LigneSansReponse] = []
        for e in try await episodesSansReponse() {
            var nom = "Élève"
            do {
                let f = try await ficheEleve(e.eleveId)
                nom = "\(f.prenom) \(f.nom)"
            } catch ErreurApi.interdit(_) {
            } catch ErreurApi.introuvable(_) {
            }
            r.append(LigneSansReponse(episode: e, nom: nom))
        }
        return r
    }

    func tracerContact(_ corps: TracerContactBody, cle: String? = nil) async throws -> ContactTrace {
        try decoder(try await envoyer("POST", "/assiduite/contacts", corps: try Self.encodeur.encode(corps), cle: cle))
    }
}

extension Module {
    /// « Familles à relancer » (socle 12, AS5) : la vie scolaire voit les absences sans réponse et trace ses contacts avec les familles.
    public static let relancesFamilles = Module(id: "relancesFamilles", titre: "Familles à relancer", ordre: 242, symbole: "phone.badge.checkmark")
}

extension DeclarationModule {
    public static let relancesFamilles = DeclarationModule(.relancesFamilles) {
        $0.profil == .personnel && $0.aEtablissement("assiduite.suivre")
    }
}

// MARK: Qualifier une absence d'élève (socle 12, AS3)

public struct EpisodeAQualifier: Codable, Equatable, Sendable, Identifiable {
    public let id: String
    public let eleveLabel: String?
    public let jourDebut: String
    public let jourFin: String
    public let version: Int
}

public struct QualifierBody: Codable, Equatable, Sendable {
    public let qualification: String
    public let version: Int
    public init(qualification: String, version: Int) { self.qualification = qualification; self.version = version }
}

public enum Qualifications {
    public static let choix: [(code: String, libelle: String)] = [("reputee_legitime", "Motif légitime"), ("excuse_valable", "Excuse valable"), ("non_valable", "Motif non retenu"), ("sans_motif", "Sans motif")]
}

public extension ApiClient {
    /// File de la vie scolaire (droit `absences.lire_motif` : le serveur refuse les autres).
    func episodesAQualifier() async throws -> [EpisodeAQualifier] { try await get("/assiduite/episodes?limite=50") }

    func qualifierEpisode(_ id: String, _ corps: QualifierBody, cle: String? = nil) async throws {
        _ = try await envoyer("POST", "/assiduite/episodes/\(seg(id))/qualification", corps: try Self.encodeur.encode(corps), cle: cle)
    }
}
