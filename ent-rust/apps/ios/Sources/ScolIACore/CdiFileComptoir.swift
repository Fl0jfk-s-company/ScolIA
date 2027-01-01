import Foundation

// Comptoir du CDI hors ligne (socle 45, lot BIB9, CDI-258), miroir de `CdiFileComptoir.kt` : pendant une coupure, les
// prêts et les retours sont gardés sur l'appareil, dans un magasin à part du cache de lecture (qu'une session expirée
// efface), rangés par personne et établissement, au plus trois jours, chacun avec sa clé d'idempotence. Le serveur décide à l'envoi ; un refus devient un conflit montré au comptoir. Le jeton de la
// carte n'est gardé que jusqu'à l'envoi du prêt et n'est jamais affiché.

public struct OperationComptoir: Codable, Equatable, Sendable {
    public let cle: String
    /// `pret` ou `retour`.
    public let genre: String
    public let code: String
    public let jeton: String?
    public let saisie: Date

    public init(cle: String, genre: String, code: String, jeton: String?, saisie: Date = Date()) {
        self.cle = cle; self.genre = genre; self.code = code; self.jeton = jeton; self.saisie = saisie
    }
}

public struct ConflitComptoir: Codable, Equatable, Sendable {
    public let genre: String
    public let code: String
    public let message: String
}

public struct EtatFileComptoir: Codable, Equatable, Sendable {
    public var attente: [OperationComptoir] = []
    public var conflits: [ConflitComptoir] = []
    public init() {}
}

@MainActor
public final class FileComptoir {
    public static let maximum = 200
    public static let duree: TimeInterval = 3 * 24 * 60 * 60
    nonisolated static let cle = "cdi.comptoir.journal"

    private let magasin: Cache
    private let proprietaire: () -> String?
    private let maintenant: () -> Date
    private var envoiEnCours = false

    /// `proprietaire` : `établissement|personne` connectée ; nul hors session.
    public init(magasin: Cache, proprietaire: @escaping () -> String?, maintenant: @escaping () -> Date = { Date() }) {
        self.magasin = magasin
        self.proprietaire = proprietaire
        self.maintenant = maintenant
    }

    private var maCle: String? { proprietaire().map { "\(Self.cle)|\($0)" } }

    /// Déconnexion voulue par la personne : ses saisies sont supprimées.
    public func abandonner() { if let c = maCle { magasin.effacer(c) } }

    /// Établissement retiré ou effacement ordonné : tout le magasin.
    public func toutEffacer() { magasin.toutEffacer() }

    public func purger() { magasin.purgerEchues(maintenant()) }

    public func etat() -> EtatFileComptoir {
        guard let c = maCle, let e = magasin.lire(c) else { return EtatFileComptoir() }
        if e.echue(maintenant()) {
            magasin.effacer(c)
            return EtatFileComptoir()
        }
        return (try? JSONDecoder().decode(EtatFileComptoir.self, from: e.json)) ?? EtatFileComptoir()
    }

    private func garder(_ etat: EtatFileComptoir) {
        guard let c = maCle else { return }
        if etat.attente.isEmpty && etat.conflits.isEmpty {
            magasin.effacer(c)
            return
        }
        guard let json = try? JSONEncoder().encode(etat) else { return }
        let t = maintenant()
        if let p = proprietaire() { ProprietairesSaisies.ajouter(magasin, p, t) }
        magasin.ecrire(c, EntreeCache(json: json, horodatage: t, expire: t.addingTimeInterval(Self.duree), plafond: Self.duree))
    }

    /// `false` : la file est pleine, rien n'a été gardé.
    public func ajouter(_ op: OperationComptoir) -> Bool {
        var e = etat()
        if maCle == nil || e.attente.count >= Self.maximum { return false }
        e.attente.append(op)
        garder(e)
        return true
    }

    private func retirer(_ cle: String, _ conflit: ConflitComptoir?) {
        var e = etat()
        e.attente.removeAll { $0.cle == cle }
        if let c = conflit { e.conflits.append(c) }
        garder(e)
    }

    public func oublierConflits() {
        var e = etat()
        e.conflits = []
        garder(e)
    }

    /// Envoie dans l'ordre de saisie ; s'arrête à la première issue incertaine, qui reste en attente.
    public func synchroniser(_ envoyer: (OperationComptoir) async throws -> Void) async throws -> EtatFileComptoir {
        if envoiEnCours { return etat() }
        envoiEnCours = true
        defer { envoiEnCours = false }
        guard let qui = proprietaire() else { return EtatFileComptoir() }
        for op in etat().attente {
            // Un changement de compte en cours d'envoi arrête tout : rien ne part sous le nom d'un autre.
            if proprietaire() != qui { break }
            do {
                try await envoyer(op)
                retirer(op.cle, nil)
            } catch let e as ErreurApi {
                switch e {
                case .nonAuthentifie, .appliTropAncienne: throw e
                default: break
                }
                if ClesIntention.incertaine(e) { break }
                retirer(op.cle, ConflitComptoir(genre: op.genre, code: op.code, message: e.localizedDescription))
            }
        }
        return etat()
    }

    public static func libelle(_ op: OperationComptoir) -> String {
        "\(op.genre == "pret" ? "Prêt" : "Retour") de \(op.code)"
    }

    public static func libelleConflit(_ c: ConflitComptoir) -> String {
        "\(c.genre == "pret" ? "Prêt" : "Retour") de \(c.code) : \(c.message)"
    }
}

public extension ApiClient {
    /// Envoi d'une opération gardée, avec la clé d'origine.
    func envoyerOperationComptoir(_ op: OperationComptoir) async throws {
        if op.genre == "pret" {
            _ = try await ouvrirPretCdi(OuvrirPretCdiBody(jeton: op.jeton ?? "", codeBarres: op.code), cle: op.cle)
        } else {
            _ = try await retourCdi(op.code, cle: op.cle)
        }
    }
}
