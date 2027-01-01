import Foundation

/// Saisies prises sans réseau et pas encore parties (appel de classe, retenues, appels de voyage, appel de nuit, émargement
/// d'examen), miroir de `SaisiesEnAttente.kt`. Elles vivent dans un magasin à part du cache de lecture (qu'une session expirée
/// efface), rangées par personne et établissement : la même personne les retrouve en se reconnectant, une autre ne les voit ni
/// ne les envoie jamais. La déconnexion volontaire (confirmée) et l'effacement demandé les suppriment.
public struct SaisiesEnAttente {
    public var appel = JournalAppelHorsLigne()
    public var retenue = JournalRetenue()
    public var voyage = JournalAppelsVoyage()
    public let nuit = JournalAppelNuit()
    public let examen = JournalExamen()

    /// `établissement|personne` ; nul hors session.
    public private(set) var proprietaire: String?

    private let magasin: Cache
    private let maintenant: () -> Date

    private static let cleAppel = "appel.hors_ligne.journal"
    private static let cleRetenue = "retenue.hors_ligne.journal"
    private static let cleVoyage = "voyage.appels_etape.journal"
    private static let cleNuit = "internat.appel_nuit.journal"
    private static let cleExamen = "examens.emargement.journal"
    private static let noms = [cleAppel, cleRetenue, cleVoyage, cleNuit, cleExamen]

    public init(magasin: Cache, maintenant: @escaping () -> Date = { Date() }) {
        self.magasin = magasin
        self.maintenant = maintenant
    }

    /// Session ouverte ou reprise : recharge les saisies de cette personne, et d'elle seule.
    public mutating func ouvrir(_ nouveau: String) {
        if nouveau == proprietaire { return }
        fermer()
        proprietaire = nouveau
        if let d = relire(Self.cleAppel), (try? appel.importer(d)) == nil { oublier(Self.cleAppel) }
        if let d = relire(Self.cleRetenue), (try? retenue.importer(d)) == nil { oublier(Self.cleRetenue) }
        if let d = relire(Self.cleVoyage), (try? voyage.importer(d)) == nil { oublier(Self.cleVoyage) }
        if let d = relire(Self.cleNuit), (try? nuit.importer(d)) == nil { oublier(Self.cleNuit) }
        if let d = relire(Self.cleExamen), (try? examen.importer(d)) == nil { oublier(Self.cleExamen) }
    }

    /// Session finie ou expirée : plus rien en mémoire ; ce qui n'est pas parti reste sur le téléphone.
    public mutating func fermer() {
        proprietaire = nil
        vider()
    }

    /// Déconnexion voulue par la personne : ses saisies sont supprimées.
    public mutating func abandonner() {
        Self.noms.forEach { oublier($0) }
        vider()
    }

    /// Établissement retiré de l'appli : ses saisies, toutes personnes confondues, et elles seules.
    public mutating func retirer(_ etablissement: String) {
        let retires = proprietaires().filter { $0.hasPrefix("\(etablissement)|") }
        for p in retires { (Self.noms + [FileComptoir.cle]).forEach { magasin.effacer("\($0)|\(p)") } }
        if proprietaire?.hasPrefix("\(etablissement)|") == true { fermer() }
        ProprietairesSaisies.garder(magasin, proprietaires().subtracting(retires), maintenant())
    }

    /// Saisies pas encore parties d'un établissement (avant de le retirer).
    public func nbDe(_ etablissement: String) -> Int {
        proprietaires().filter { $0.hasPrefix("\(etablissement)|") }.reduce(0) { total, p in
            var autre = SaisiesEnAttente(magasin: magasin, maintenant: maintenant)
            autre.ouvrir(p)
            var comptoir = 0
            if let e = magasin.lire("\(FileComptoir.cle)|\(p)"), !e.echue(maintenant()) {
                comptoir = (try? JSONDecoder().decode(EtatFileComptoir.self, from: e.json))?.attente.count ?? 0
            }
            return total + autre.nbEnAttente() + comptoir
        }
    }

    /// Effacement ordonné : tout le magasin.
    public mutating func toutEffacer() {
        magasin.toutEffacer()
        vider()
    }

    public func purger() { magasin.purgerEchues(maintenant()) }

    public func nbEnAttente() -> Int {
        appel.nbEnAttente() + retenue.nbEnAttente() + voyage.nbEnAttente() + nuit.enAttente().count + examen.enAttente().count
    }

    // Durées : la journée pour l'appel et les retenues, 24 h la nuit, 14 jours en voyage, 48 h à l'examen (délai du serveur).
    private var finDeJournee: Date { Calendar.current.startOfDay(for: maintenant()).addingTimeInterval(24 * 3600) }

    public func enregistrerAppel() {
        garder(Self.cleAppel, vide: appel.nbEnAttente() == 0, expire: finDeJournee) { try appel.exporter() }
    }

    public func enregistrerRetenue() {
        garder(Self.cleRetenue, vide: retenue.nbEnAttente() == 0, expire: finDeJournee) { try retenue.exporter() }
    }

    public func enregistrerVoyage() {
        garder(Self.cleVoyage, vide: voyage.estVide(), expire: maintenant().addingTimeInterval(DureeCache.plafondVoyage),
               plafond: DureeCache.plafondVoyage) { try voyage.exporter() }
    }

    public func enregistrerNuit() {
        garder(Self.cleNuit, vide: nuit.enAttente().isEmpty, expire: maintenant().addingTimeInterval(DureeCache.max)) { try nuit.exporter() }
    }

    public func enregistrerExamen() {
        garder(Self.cleExamen, vide: examen.enAttente().isEmpty, expire: maintenant().addingTimeInterval(2 * DureeCache.max),
               plafond: 2 * DureeCache.max) { try examen.exporter() }
    }

    private mutating func vider() {
        appel.toutEffacer()
        retenue.toutEffacer()
        voyage.toutEffacer()
        nuit.toutEffacer()
        examen.toutEffacer()
    }

    // Les noms de fichiers du magasin sont des empreintes : la liste des propriétaires est gardée à part.
    private func proprietaires() -> Set<String> { ProprietairesSaisies.lire(magasin) }

    private func cle(_ nom: String) -> String? { proprietaire.map { "\(nom)|\($0)" } }

    private func garder(_ nom: String, vide: Bool, expire: Date, plafond: TimeInterval = DureeCache.max, _ json: () throws -> Data) {
        guard let c = cle(nom) else { return }
        guard !vide, let data = try? json() else {
            magasin.effacer(c)
            return
        }
        if let p = proprietaire { ProprietairesSaisies.ajouter(magasin, p, maintenant()) }
        magasin.ecrire(c, EntreeCache(json: data, horodatage: maintenant(), expire: expire, plafond: plafond))
    }

    private func relire(_ nom: String) -> Data? {
        guard let c = cle(nom), let e = magasin.lire(c) else { return nil }
        if e.echue(maintenant()) { magasin.effacer(c); return nil }
        return e.json
    }

    private func oublier(_ nom: String) { if let c = cle(nom) { magasin.effacer(c) } }
}

/// Qui a des saisies gardées dans le magasin. Écrit avec la première saisie d'une personne, jamais à la connexion : ouvrir une
/// session ne doit pas dépendre d'une écriture.
enum ProprietairesSaisies {
    static let cle = "saisies.proprietaires"

    static func lire(_ magasin: Cache) -> Set<String> {
        guard let e = magasin.lire(cle), let t = String(data: e.json, encoding: .utf8) else { return [] }
        return Set(t.split(separator: "\n").map(String.init))
    }

    static func ajouter(_ magasin: Cache, _ qui: String, _ t: Date) { garder(magasin, lire(magasin).union([qui]), t) }

    static func garder(_ magasin: Cache, _ liste: Set<String>, _ t: Date) {
        if liste.isEmpty { return magasin.effacer(cle) }
        magasin.ecrire(cle, EntreeCache(json: Data(liste.joined(separator: "\n").utf8), horodatage: t,
                                        expire: t.addingTimeInterval(DureeCache.plafondVoyage), plafond: DureeCache.plafondVoyage))
    }
}
