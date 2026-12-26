import Foundation

// « Qui appeler ? », miroir de `QuiAppeler.kt` : le mobile cherche et appelle, la liste se tient sur le web. Les numéros
// d'urgence sont dans l'application : ils restent là sans réseau.

public struct NumeroTel: Decodable, Equatable, Identifiable, Sendable {
    public let id: String
    public let libelle: String
    public let poste: String?
    public let ligneDirecte: String?
    public let portable: String?
    public let synonymes: String?

    public init(id: String, libelle: String, poste: String? = nil, ligneDirecte: String? = nil, portable: String? = nil,
                synonymes: String? = nil) {
        self.id = id
        self.libelle = libelle
        self.poste = poste
        self.ligneDirecte = ligneDirecte
        self.portable = portable
        self.synonymes = synonymes
    }
}

public struct Appelable: Equatable, Sendable {
    public let titre: String
    public let numero: String
}

public enum QuiAppeler {
    public static let chemin = "/personnels/telephones"

    public static let urgences: [Appelable] = [
        Appelable(titre: "SAMU", numero: "15"),
        Appelable(titre: "Police, gendarmerie", numero: "17"),
        Appelable(titre: "Pompiers", numero: "18"),
        Appelable(titre: "Urgence européenne", numero: "112"),
        Appelable(titre: "Urgence par SMS (sourds et malentendants)", numero: "114"),
        Appelable(titre: "Enfance en danger", numero: "119"),
        Appelable(titre: "Harcèlement et cyberharcèlement", numero: "3018"),
    ]

    public static func simplifier(_ s: String) -> String {
        s.folding(options: [.diacriticInsensitive, .caseInsensitive], locale: Locale(identifier: "fr_FR"))
    }

    private static func distance(_ a: [Character], _ b: [Character], _ max: Int) -> Int {
        if abs(a.count - b.count) > max { return max + 1 }
        var ligne = Array(0...b.count)
        for (i, ca) in a.enumerated() {
            var diag = ligne[0]
            ligne[0] = i + 1
            for (j, cb) in b.enumerated() {
                let haut = ligne[j + 1]
                ligne[j + 1] = min(diag + (ca == cb ? 0 : 1), haut + 1, ligne[j] + 1)
                diag = haut
            }
        }
        return ligne[b.count]
    }

    private static func score(_ cherche: String, _ connu: String) -> Int? {
        if connu.hasPrefix(cherche) { return 0 }
        if connu.contains(cherche) { return 1 }
        let a = Array(cherche)
        if a.count <= 3 { return nil }
        let max = a.count <= 7 ? 1 : 2
        let b = Array(connu)
        let d = min(distance(a, b, max), distance(a, Array(b.prefix(a.count)), max))
        return d <= max ? 1 + d : nil
    }

    private static func mots(_ s: String) -> [String] {
        simplifier(s).split { !$0.isLetter && !$0.isNumber }.map(String.init)
    }

    /// Les entrées qui répondent à tous les mots saisis, les plus proches d'abord.
    public static func chercher(_ liste: [NumeroTel], _ saisie: String) -> [NumeroTel] {
        let cherches = mots(saisie)
        if cherches.isEmpty { return liste }
        let trouves: [(Int, Int, NumeroTel)] = liste.enumerated().compactMap { rang, n in
            let connus = mots([n.libelle, n.synonymes, n.poste, n.ligneDirecte].compactMap { $0 }.joined(separator: " "))
            var total = 0
            for m in cherches {
                guard let s = connus.compactMap({ score(m, $0) }).min() else { return nil }
                total += s
            }
            return (total, rang, n)
        }
        return trouves.sorted { ($0.0, $0.1) < ($1.0, $1.1) }.map { $0.2 }
    }

    /// Numéros que l'on peut composer : un poste interne ne s'appelle pas depuis un téléphone extérieur.
    public static func appelables(_ n: NumeroTel) -> [Appelable] {
        var sortie: [Appelable] = []
        if let l = n.ligneDirecte { sortie.append(Appelable(titre: "Ligne directe", numero: l)) }
        if let p = n.portable { sortie.append(Appelable(titre: "Portable", numero: p)) }
        return sortie
    }

    public static func lienTel(_ numero: String) -> String {
        // Dans « +33 (0)2 35… », le « (0) » ne se compose pas.
        let international = numero.drop { $0 == " " }.hasPrefix("+")
        let compose = international ? numero.replacingOccurrences(of: "(0)", with: "") : numero
        return "tel:" + compose.filter { $0.isNumber || $0 == "+" }
    }
}

public extension Module {
    static let quiAppeler = Module(id: "quiAppeler", titre: "Qui appeler ?", ordre: 136, symbole: "phone")
}

public extension QuiAppeler {
    /// Droit `personnels.annuaire`, comme l'annuaire interne.
    static let declaration = DeclarationModule(.quiAppeler) { c in c.profil == .personnel && c.a("personnels.annuaire") }
}

public extension ApiClient {
    func numerosTelephone() async throws -> [NumeroTel] {
        try await get(QuiAppeler.chemin)
    }
}
