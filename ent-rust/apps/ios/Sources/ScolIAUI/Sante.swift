#if os(iOS)
import ScolIACore
import SwiftUI

let ecranInfirmerie = EcranDeclare(.infirmerie) { EcranInfirmerie(modele: $0.modele) }
let ecranMonPai = EcranDeclare(.monPai) { EcranMonPai(modele: $0.modele, me: $0.me, espace: $0.espace) }

// Santé (socle 34, mobile S11), miroir de `Sante.kt` (écrans). Données de santé : lues **à chaque ouverture** auprès du
// serveur (jamais via le cache hors ligne), aucun rafraîchissement automatique (chaque lecture est tracée), rien n'est
// conservé sur l'appareil, contenu masqué pendant une recopie d'écran. Le registre ne porte ni motif ni soin. Un 403 se
// lit « information non disponible », sans révéler d'existence.

private let indisponible = "Information non disponible."

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

/// `2026-12-05T09:10:00Z` devient `09:10` ; un format inattendu est rendu tel quel.
private func heureHm(_ iso: String?) -> String? {
    guard let iso else { return nil }
    return iso.count >= 16 ? String(iso.dropFirst(11).prefix(5)) : iso
}

// `masqueSiCapture()` : défini dans Inclusion.swift (même code ; le doublon privé empêchait la compilation iOS).

/// Exécute une écriture de santé : session perdue, appli trop ancienne, sinon le message du serveur (`nil` : réussi).
@MainActor
private func ecrire(_ modele: AppModele, _ action: () async throws -> Void) async -> String? {
    do {
        try await action()
        return nil
    } catch ErreurApi.nonAuthentifie {
        modele.sessionPerdue()
        return nil
    } catch ErreurApi.appliTropAncienne(let m) {
        modele.miseAJourRequise = m
        return nil
    } catch is CancellationError {
        return nil
    } catch {
        return error.localizedDescription
    }
}

// MARK: - Infirmière : file et PAI

struct EcranInfirmerie: View {
    let modele: AppModele
    @State private var onglet = 0

    var body: some View {
        VStack {
            Picker("Infirmerie", selection: $onglet) {
                Text("À l'infirmerie").tag(0)
                Text("PAI").tag(1)
                Text("Passages").tag(2)
            }
            .pickerStyle(.segmented)
            .padding(.horizontal)
            if onglet == 0 {
                FileDeLInfirmerie(modele: modele)
            } else if onglet == 1 {
                RegistreDesPai(modele: modele)
            } else {
                PassagesDuJour(modele: modele)
            }
        }
        .navigationTitle("Infirmerie")
        .masqueSiCapture()
    }
}

private struct FileDeLInfirmerie: View {
    let modele: AppModele
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sante-file#\(version)", charger: { direct(try await modele.client!.fileInfirmerie()) }) { f, recharger in
                if !f.infirmerie.ouverte {
                    Text(Sante.libelleCause(f.infirmerie.cause)).font(Academie.police(.headline)).foregroundStyle(.red)
                    if let c = f.infirmerie.consigne, !c.isEmpty { Text(c).font(Academie.police(.subheadline)) }
                }
                if let m = message { MessageErreur(texte: m) }
                Section("En route (\(f.enRoute.count))") {
                    if f.enRoute.isEmpty { Text("Personne n'est en route.") }
                    ForEach(f.enRoute) { m in
                        LigneEnRoute(modele: modele, mouvement: m) { retour in message = retour; recharger() }
                    }
                }
                Section("À l'infirmerie (\(f.presents.count))") {
                    if f.presents.isEmpty { Text("Personne à l'infirmerie.") }
                    ForEach(f.presents) { m in
                        LignePresent(modele: modele, mouvement: m) { retour in message = retour; recharger() }
                        NavigationLink("Famille et remise") {
                            FicheFamilleSante(modele: modele, mouvement: m, remis: recharger)
                        }
                        .accessibilityIdentifier("famille-\(m.id)")
                    }
                }
                if !f.aValider.isEmpty {
                    Section("Premiers secours à valider (\(f.aValider.count))") {
                        ForEach(f.aValider) { Ligne(titre: $0.eleveNom, detail: $0.classe, droite: heureHm($0.arriveeLe)) }
                        Text("La validation se fait sur le web.").font(Academie.police(.footnote))
                    }
                }
            }
        }
    }
}

private struct LigneEnRoute: View {
    let modele: AppModele
    let mouvement: MouvementInfirmerie
    let termine: (String?) -> Void
    @State private var envoi = false
    @State private var confidentiel = false

    var body: some View {
        VStack(alignment: .leading) {
            Ligne(titre: mouvement.eleveNom + (mouvement.urgent ? " · urgent" : ""), detail: mouvement.classe, droite: heureHm(mouvement.envoyeLe))
            Toggle("Arrivée confidentielle (aucun lieu publié, hors vue de la vie scolaire)", isOn: $confidentiel)
                .accessibilityIdentifier("confidentiel-\(mouvement.id)")
            Button("Est arrivé(e)") {
                envoi = true
                let corps = ArriveeBody(eleveId: mouvement.eleveId, confidentiel: confidentiel)
                Task { @MainActor in
                    let retour = await ecrire(modele) {
                        _ = try await modele.cles.executer(Sante.intentionArrivee(corps)) { k in
                            try await modele.client!.enregistrerArrivee(corps, cle: k)
                        }
                    }
                    envoi = false
                    termine(retour)
                }
            }
            .buttonStyle(.borderedProminent)
            .disabled(envoi)
            .accessibilityIdentifier("arrive-\(mouvement.id)")
        }
    }
}

private struct LignePresent: View {
    let modele: AppModele
    let mouvement: MouvementInfirmerie
    let termine: (String?) -> Void
    @State private var dialogue = false

    var body: some View {
        let repos = heureHm(mouvement.reposJusqua).map { "repos jusqu'à \($0)" }
        VStack(alignment: .leading) {
            Ligne(titre: mouvement.eleveNom, detail: [mouvement.classe, repos].compactMap { $0 }.joined(separator: " · "), droite: heureHm(mouvement.arriveeLe))
            Button("Issue") { dialogue = true }
                .buttonStyle(.bordered)
                .accessibilityIdentifier("issue-\(mouvement.id)")
        }
        .sheet(isPresented: $dialogue) {
            DialogueIssue(modele: modele, mouvement: mouvement) { retour in
                dialogue = false
                termine(retour)
            }
        }
    }
}

/// Issue en deux gestes : choisir, puis confirmer. Les issues graves et les secours demandent le numéro appelé.
private struct DialogueIssue: View {
    let modele: AppModele
    let mouvement: MouvementInfirmerie
    let termine: (String?) -> Void
    @State private var choix: String?
    @State private var numero: String?
    @State private var envoi = false
    @Environment(\.dismiss) private var fermer

    private var erreur: String? { choix.flatMap { Sante.erreurIssue($0, numero) } }

    var body: some View {
        NavigationStack {
            Form {
                Section("Issue") {
                    ForEach(Sante.issues, id: \.self) { i in
                        Button {
                            choix = i
                            if i != "secours" { numero = nil }
                        } label: {
                            HStack {
                                Text(Sante.libelleIssue(i))
                                Spacer()
                                if i == choix { Image(systemName: "checkmark") }
                            }
                        }
                        .accessibilityIdentifier("choix-\(i)")
                    }
                }
                if choix == "secours" {
                    Section("Numéro appelé") {
                        Picker("Numéro", selection: Binding(get: { numero ?? "" }, set: { numero = $0.isEmpty ? nil : $0 })) {
                            ForEach(Sante.numerosSecours, id: \.self) { Text($0).tag($0) }
                        }
                        .pickerStyle(.segmented)
                    }
                }
                if let c = choix, Sante.issueGrave(c) {
                    Text("Cette issue est enregistrée au registre et signalée à la vie scolaire.").font(Academie.police(.footnote))
                }
                Text("La remise à la famille, à l'internat ou au transport se fait depuis « Famille et remise ».").font(Academie.police(.footnote))
            }
            .navigationTitle("Issue de \(mouvement.eleveNom)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fermer() }.disabled(envoi) }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Confirmer") { confirmer() }.disabled(choix == nil || erreur != nil || envoi)
                }
            }
        }
        .interactiveDismissDisabled(envoi)
    }

    private func confirmer() {
        guard let issue = choix else { return }
        envoi = true
        let corps = Sante.corpsIssue(issue, numero)
        Task { @MainActor in
            let retour = await ecrire(modele) {
                _ = try await modele.cles.executer(Sante.intentionIssue(mouvement.id, corps)) { k in
                    try await modele.client!.poserIssue(mouvement.id, corps, cle: k)
                }
            }
            envoi = false
            termine(retour)
        }
    }
}

private func detailRegistre(_ l: LignePai) -> String {
    var etat = [Sante.libelleEtatPai(l.etat)]
    if let v = l.versionASigner { etat.append("version \(v) à signer") }
    if l.aRegulariser { etat.append("à régulariser") }
    if l.soinsSuspendus { etat.append("soins suspendus") }
    if l.ordonnanceRequise { etat.append("ordonnance requise") }
    return ([l.classe].compactMap { $0 } + [etat.joined(separator: " · ")]).joined(separator: " · ")
}

private struct RegistreDesPai: View {
    let modele: AppModele

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sante-registre-pai", charger: { direct(try await ouvertSinon([LignePai]()) { try await modele.client!.registrePai() }) }) { lignes, _ in
                if lignes.isEmpty { Text("Aucun PAI à afficher.") }
                ForEach(lignes.filter(Sante.aTraiter) + lignes.filter { !Sante.aTraiter($0) }) { l in
                    Ligne(titre: "\(l.nom) \(l.prenom)", detail: detailRegistre(l), droite: l.echeance.map { "échéance \(dateFr($0))" })
                }
                Text("La rédaction et les signatures se font sur le web.").font(Academie.police(.footnote))
            }
        }
    }
}

// MARK: - Élève et famille : le PAI

struct EcranMonPai: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    @State private var infirmerie: [String] = []

    var body: some View {
        VStack(spacing: 0) {
            if !infirmerie.isEmpty { CarteInfirmerie(lignes: infirmerie).padding(.horizontal) }
            switch espace.profil {
            case .eleve:
                if let id = me.eleveId { PaiDe(modele: modele, eleveId: id) } else { Text("Compte élève non lié.") }
            case .famille:
                AvecEnfants(modele: modele) { e in PaiDe(modele: modele, eleveId: e.id) }
            case .personnel:
                Text(indisponible)
            }
        }
        .navigationTitle("Projet d'accueil individualisé")
        .task { infirmerie = await lignesInfirmerie(modele) }
        .masqueSiCapture()
    }
}

private struct PaiDe: View {
    let modele: AppModele
    let eleveId: String

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "sante-pai-\(eleveId)", charger: { direct(try await ouvertSinon(PaiDeLEleve?.none) { try await modele.client!.paiDeLEleve(eleveId) }) }) { (pai: PaiDeLEleve?, recharger) in
                if let pai {
                    let periode = [pai.du.map { "depuis le \(dateFr($0))" }, pai.echeance.map { "à renouveler avant le \(dateFr($0))" }].compactMap { $0 }.joined(separator: " · ")
                    Ligne(titre: Sante.libelleEtatPai(pai.etat), detail: periode.isEmpty ? nil : periode)
                    if pai.soinsSuspendus { Text("Les soins sont suspendus : voyez l'infirmerie.").foregroundStyle(.red) }
                    if let v = Sante.versionAffichee(pai) {
                        Section {
                            Ligne(titre: "Version \(v.version)", detail: Sante.libelleStatutVersion(v.statut))
                            ForEach(Array(v.signatures.enumerated()), id: \.offset) { _, s in
                                Ligne(titre: Sante.libellePartie(s.partie), detail: s.moi ? "signé par vous" : "signé", droite: dateFr(s.signeLe))
                            }
                            let manque = Sante.manquantes(v)
                            if !manque.isEmpty { Text("Signatures attendues : \(manque.joined(separator: ", ")).") }
                        }
                        SignerPai(modele: modele, pai: pai, version: v, recharger: recharger)
                    }
                    Text("Le contenu détaillé se consulte sur le web.").font(Academie.police(.footnote))
                } else {
                    Text("Aucun PAI à afficher.")
                }
            }
        }
    }
}
#endif
