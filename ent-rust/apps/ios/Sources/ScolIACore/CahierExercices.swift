import Foundation

// Exercices à correction automatique (socle 20, C10), côté élève, miroir de `CahierExercices.kt`. Le serveur décide de tout :
// tentatives, durée accordée, correction (R-C31) et appareil qui a la main. Un score est une proposition, pas une note.

public struct ExerciceEleve: Decodable, Equatable, Identifiable, Sendable {
    public let exerciceId: String
    public let titre: String
    public let consigne: String
    public let nbQuestions: Int
    public let bareme: Double
    public let tentativesMax: Int
    public let tentativesFaites: Int
    public let dureeAccordeeMin: Int?
    public let tentativeOuverteId: String?
    public let dernierScore: Double?
    public let peutCommencer: Bool
    public var id: String { exerciceId }
}

public struct ChoixSujet: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
}

public struct QuestionSujet: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let rang: Int
    public let type: String
    public let enonce: String
    public let points: Double
    public let choix: [ChoixSujet]
    public let propositions: [String]
    public let nbTrous: Int
}

/// Élément d'une réponse : un choix retenu, une valeur saisie, et le rang (trou ou position).
public struct ElementReponse: Codable, Equatable, Sendable {
    public let rang: Int
    public let choixId: String?
    public let valeur: String?
    public init(rang: Int, choixId: String?, valeur: String?) {
        self.rang = rang
        self.choixId = choixId
        self.valeur = valeur
    }
}

public struct ReponseSaisie: Decodable, Equatable, Sendable {
    public let questionId: String
    public let elements: [ElementReponse]
}

public struct ReponseAttendue: Decodable, Equatable, Sendable {
    public let trou: Int
    public let valeur: String
}

public struct CorrectionExercice: Decodable, Equatable, Sendable {
    public let questionId: String
    public let correcte: Bool
    public let points: Double
    public let choixCorrects: [String]
    public let appariements: [ElementReponse]
    public let ordreAttendu: [String]
    public let reponsesAcceptees: [ReponseAttendue]
    public let explication: String?
    public let complete: Bool
}

public struct TentativeExercice: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let titre: String
    public let consigne: String
    public let termineeLe: String?
    public let secondesRestantes: Int64?
    public let questions: [QuestionSujet]
    public let reponses: [ReponseSaisie]
    public let scorePropose: Double?
    public let bareme: Double
    public let corrections: [CorrectionExercice]
}

struct AppareilExercice: Encodable { let appareil: String }

struct ReponseExercice: Encodable {
    let appareil: String
    let elements: [ElementReponse]
}

public struct ReponseEnregistree: Decodable, Equatable, Sendable {
    public let questionId: String
    public let correction: CorrectionExercice?
}

/// Logique d'écran pure (testée hors iOS).
public enum ExercicesRegles {
    public static func nombre(_ x: Double) -> String {
        if x == x.rounded(.down) { return String(Int64(x)) }
        var s = String(format: "%.2f", x)
        while s.hasSuffix("0") { s.removeLast() }
        return s.replacingOccurrences(of: ".", with: ",")
    }

    public static func points(_ p: Double) -> String { "\(nombre(p)) point\(p >= 2 ? "s" : "")" }

    public static func score(_ s: Double, _ bareme: Double) -> String { "\(nombre(s)) / \(nombre(bareme))" }

    public static func minuteur(_ secondes: Int64) -> String {
        let s = max(secondes, 0)
        let reste = s % 60
        return "\(s / 60):\(reste < 10 ? "0" : "")\(reste)"
    }

    /// Libellé du bouton, `nil` si l'élève ne peut plus rien faire.
    public static func action(_ e: ExerciceEleve) -> String? {
        if e.tentativeOuverteId != nil { return "Reprendre" }
        if !e.peutCommencer { return nil }
        return e.tentativesFaites > 0 ? "Recommencer" : "Commencer"
    }

    public static func tentatives(_ e: ExerciceEleve) -> String { "\(e.tentativesFaites) tentative(s) faite(s) sur \(e.tentativesMax)" }

    public static func elementsChoix(_ retenus: [String]) -> [ElementReponse] {
        retenus.sorted().map { ElementReponse(rang: 1, choixId: $0, valeur: nil) }
    }

    public static func elementsTexte(_ texte: String) -> [ElementReponse] {
        texte.isEmpty ? [] : [ElementReponse(rang: 1, choixId: nil, valeur: texte)]
    }

    public static func elementsTrous(_ valeurs: [String]) -> [ElementReponse] {
        valeurs.enumerated().filter { !$0.element.isEmpty }.map { ElementReponse(rang: $0.offset + 1, choixId: nil, valeur: $0.element) }
    }

    public static func elementsAssociation(_ paires: [String: String]) -> [ElementReponse] {
        paires.filter { !$0.value.isEmpty }.sorted { $0.key < $1.key }.map { ElementReponse(rang: 1, choixId: $0.key, valeur: $0.value) }
    }

    /// Mise en ordre : la position (1 à n) de chaque élément ; `nil` si une position sert deux fois.
    public static func elementsOrdre(_ positions: [String: Int]) -> [ElementReponse]? {
        if Set(positions.values).count != positions.count { return nil }
        return positions.sorted { $0.value < $1.value }.map { ElementReponse(rang: $0.value, choixId: $0.key, valeur: nil) }
    }

    /// Espaces de bord retirés juste avant l'envoi (la saisie en cours les garde).
    public static func epurer(_ e: [ElementReponse]) -> [ElementReponse] {
        e.map { ElementReponse(rang: $0.rang, choixId: $0.choixId, valeur: $0.valeur?.trimmingCharacters(in: .whitespacesAndNewlines)) }
            .filter { $0.choixId != nil || !($0.valeur ?? "").isEmpty }
    }

    public static func choixRetenus(_ e: [ElementReponse]) -> [String] { e.compactMap(\.choixId) }

    public static func texteSaisi(_ e: [ElementReponse]) -> String { e.compactMap(\.valeur).first ?? "" }

    public static func trousSaisis(_ nb: Int, _ e: [ElementReponse]) -> [String] {
        (0..<max(nb, 0)).map { i in e.first { $0.rang == i + 1 }?.valeur ?? "" }
    }

    public static func paires(_ e: [ElementReponse]) -> [String: String] {
        var r: [String: String] = [:]
        for x in e { if let c = x.choixId, let v = x.valeur { r[c] = v } }
        return r
    }

    public static func positions(_ e: [ElementReponse]) -> [String: Int] {
        var r: [String: Int] = [:]
        for x in e { if let c = x.choixId { r[c] = x.rang } }
        return r
    }

    public static func repondues(_ questions: [QuestionSujet], _ reponses: [String: [ElementReponse]]) -> Int {
        questions.filter { !(reponses[$0.id] ?? []).isEmpty }.count
    }

    public static func verdict(_ c: CorrectionExercice) -> String {
        if c.correcte { return "Correct : \(points(c.points))." }
        return c.points > 0 ? "Partiellement correct : \(points(c.points))." : "Incorrect : 0 point."
    }

    /// Le corrigé en phrases, seulement si le serveur l'a servi en entier.
    public static func corrige(_ q: QuestionSujet, _ c: CorrectionExercice) -> [String] {
        guard c.complete else { return [] }
        func libelle(_ id: String) -> String { q.choix.first { $0.id == id }?.libelle ?? "" }
        var l: [String] = []
        if !c.choixCorrects.isEmpty && q.type != "ordre" { l.append("Bonne réponse : \(c.choixCorrects.map(libelle).joined(separator: ", "))") }
        for a in c.appariements { if let id = a.choixId { l.append("\(libelle(id)) : \(a.valeur ?? "")") } }
        if !c.ordreAttendu.isEmpty { l.append("Ordre attendu : \(c.ordreAttendu.map(libelle).joined(separator: ", "))") }
        if !c.reponsesAcceptees.isEmpty {
            l.append("Réponse attendue : " + c.reponsesAcceptees.map { q.nbTrous > 1 ? "trou \($0.trou) : \($0.valeur)" : $0.valeur }.joined(separator: ", "))
        }
        if let e = c.explication, !e.isEmpty { l.append(e) }
        return l
    }
}

public extension ApiClient {
    func exercicesDuTravail(_ travailId: String) async throws -> [ExerciceEleve] {
        try await get("/cahier/c10/travaux/\(seg(travailId))/passation")
    }

    /// Commencer (ou reprendre) : le jeton d'appareil, tiré au hasard, n'est gardé que le temps de la tentative.
    func commencerExercice(_ travailId: String, _ exerciceId: String, appareil: String) async throws -> TentativeExercice {
        try decoder(try await envoyer("POST", "/cahier/c10/travaux/\(seg(travailId))/exercices/\(seg(exerciceId))/tentatives",
                                      corps: try Self.encodeur.encode(AppareilExercice(appareil: appareil))))
    }

    func tentativeExercice(_ id: String) async throws -> TentativeExercice {
        try await get("/cahier/c10/tentatives/\(seg(id))")
    }

    func repondreExercice(_ tentativeId: String, _ questionId: String, appareil: String, _ elements: [ElementReponse]) async throws -> ReponseEnregistree {
        try decoder(try await envoyer("PUT", "/cahier/c10/tentatives/\(seg(tentativeId))/reponses/\(seg(questionId))",
                                      corps: try Self.encodeur.encode(ReponseExercice(appareil: appareil, elements: ExercicesRegles.epurer(elements)))))
    }

    func terminerExercice(_ tentativeId: String, appareil: String) async throws -> TentativeExercice {
        try decoder(try await envoyer("POST", "/cahier/c10/tentatives/\(seg(tentativeId))/terminer",
                                      corps: try Self.encodeur.encode(AppareilExercice(appareil: appareil))))
    }
}
