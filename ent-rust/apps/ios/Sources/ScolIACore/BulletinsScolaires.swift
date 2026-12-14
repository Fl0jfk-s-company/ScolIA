import Foundation

// Bulletins scolaires de l'enfant, côté famille (socle 23, lot B12 « mes bulletins »), miroir de `BulletinsScolaires.kt`.
// Sources : `ent-types/src/evaluations.rs`, routes `GET /evaluations/eleves/{id}/bulletins` et `GET /evaluations/bulletins/{id}` :
// la famille ne reçoit que les versions **publiées**. **Lecture seule**, rien en cache hors ligne ; le PDF et la demande
// d'explication restent sur le web.

public struct BulletinEleve: Decodable, Equatable, Sendable, Identifiable {
    public let id: String
    public let periodeId: String?
    public let version: Int?
    public let statut: String?
    public let publieLe: String?
    public let motif: String?
    public init(id: String, periodeId: String? = nil, version: Int? = 1, statut: String? = "publie", publieLe: String? = nil, motif: String? = nil) {
        self.id = id; self.periodeId = periodeId; self.version = version; self.statut = statut; self.publieLe = publieLe; self.motif = motif
    }
}

public struct LigneBulletin: Decodable, Equatable, Sendable {
    public let matiere: String
    public let coef: Double?
    public let moyenne: Double?
    public let moyenneClasse: Double?
    public let appreciation: String?
}

public struct ConseilBulletin: Decodable, Equatable, Sendable {
    public let appreciation: String?
    public let mention: String?
    public let avisOrientation: String?
}

public struct ContenuBulletin: Decodable, Equatable, Sendable {
    public let elevePrenom: String?
    public let eleveNom: String?
    public let classe: String?
    public let periodeLibelle: String?
    public let lignes: [LigneBulletin]?
    public let moyenneGenerale: Double?
    public let moyenneGeneraleClasse: Double?
    public let appreciationGenerale: String?
    public let conseil: ConseilBulletin?
    public let absences: Int?
    public let absencesNonJustifiees: Int?
    public let retards: Int?
}

public struct DetailBulletin: Decodable, Equatable, Sendable {
    public let bulletin: BulletinEleve
    public let contenu: ContenuBulletin
}

/// Logique d'écran pure (testée hors iOS). Le serveur décide de tout ; l'appli n'affiche que le bulletin figé.
public enum BulletinsScolaires {
    public static let prefixeChemins = "/evaluations/"

    public static let mentionWeb = "La demande d'explication sur une appréciation se fait pour l'instant sur le web."

    public static let messagePdfIllisible = "Le bulletin n'a pas pu être affiché."

    /// Le bulletin en PDF (copie figée de la version publiée).
    public static func pdf(_ id: String) -> String { "/evaluations/bulletins/\(id)/pdf" }

    /// `12,5` ; `—` sans note (un chiffre n'est jamais inventé).
    public static func note(_ n: Double?) -> String {
        guard let n else { return "—" }
        var t = String(format: "%.2f", locale: Locale(identifier: "en_US_POSIX"), n).replacingOccurrences(of: ".", with: ",")
        while t.hasSuffix("0") { t.removeLast() }
        if t.hasSuffix(",") { t.removeLast() }
        return t
    }

    /// Les plus récents d'abord (date de publication), puis version décroissante ; ordre stable.
    public static func ordonner(_ l: [BulletinEleve]) -> [BulletinEleve] {
        l.sorted { a, b in
            let pa = a.publieLe ?? "", pb = b.publieLe ?? ""
            if pa != pb { return pa > pb }
            let va = a.version ?? 1, vb = b.version ?? 1
            if va != vb { return va > vb }
            return a.id < b.id
        }
    }

    public static func titre(_ b: BulletinEleve) -> String { "Bulletin" + ((b.version ?? 1) > 1 ? " (version \(b.version ?? 1))" : "") }

    public static func detail(_ b: BulletinEleve) -> String {
        let d = (b.publieLe ?? "").prefix(10).split(separator: "-")
        return d.count == 3 ? "Publié le \(d[2])/\(d[1])/\(d[0])" : "Publié"
    }

    public static func ligne(_ l: LigneBulletin) -> String {
        var r = note(l.moyenne)
        if let c = l.moyenneClasse { r += " · classe \(note(c))" }
        r += " · coef. \(note(l.coef ?? 1))"
        return r
    }

    /// Lignes de synthèse : moyenne générale, assiduité, avis du conseil. Les parties absentes sont omises.
    public static func synthese(_ c: ContenuBulletin) -> [String] {
        func net(_ s: String?) -> String? {
            guard let t = s?.trimmingCharacters(in: .whitespacesAndNewlines), !t.isEmpty else { return nil }
            return t
        }
        var r = ["Moyenne générale : \(note(c.moyenneGenerale))" + (c.moyenneGeneraleClasse.map { " (classe \(note($0)))" } ?? "")]
        r.append("Absences : \(c.absences ?? 0) dont \(c.absencesNonJustifiees ?? 0) non justifiées · retards : \(c.retards ?? 0)")
        if let a = net(c.appreciationGenerale) { r.append("Appréciation générale : \(a)") }
        if let k = c.conseil {
            if let m = net(k.mention) { r.append("Mention : \(m)") }
            if let a = net(k.appreciation) { r.append("Conseil de classe : \(a)") }
            if let o = net(k.avisOrientation) { r.append("Avis d'orientation : \(o)") }
        }
        return r
    }
}

public extension ApiClient {
    /// `GET /evaluations/eleves/{id}/bulletins` : versions publiées pour la famille.
    func bulletinsEleve(_ eleveId: String) async throws -> [BulletinEleve] { try await get("/evaluations/eleves/\(seg(eleveId))/bulletins") }
    /// `GET /evaluations/bulletins/{id}/pdf` : octets du PDF, en mémoire seulement ; le serveur juge le droit (404 neutre sinon).
    func bulletinPdf(_ id: String) async throws -> Data { try await envoyer("GET", "/evaluations/bulletins/\(seg(id))/pdf", corps: nil) }
    /// `GET /evaluations/bulletins/{id}` : le bulletin figé ; « introuvable » hors lien parent-enfant.
    func detailBulletin(_ id: String) async throws -> DetailBulletin { try await get("/evaluations/bulletins/\(seg(id))") }
}

// MARK: - Module (registre)

extension Module {
    /// Bulletins scolaires (socle 23) : bulletins publiés des enfants ; lecture, pour les familles et les élèves.
    public static let bulletins = Module(id: "bulletins", titre: "Bulletins", ordre: 206, symbole: "doc.text")
}

extension DeclarationModule {
    public static let bulletins = DeclarationModule(.bulletins) { $0.profil == .famille || $0.profil == .eleve }
}
