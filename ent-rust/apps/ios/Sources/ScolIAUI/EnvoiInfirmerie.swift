#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

let ecranEnvoiInfirmerie = EcranDeclare(.envoiInfirmerie) { EcranEnvoiInfirmerie(modele: $0.modele) }

/// Santé (socle 34, S2), miroir de `EnvoiInfirmerie.kt` : envoyer un élève à l'infirmerie et suivre mes envois (billet de
/// retour). Aucun motif n'est demandé (donnée de santé). Le serveur juge et son refus s'affiche tel quel. Lecture directe,
/// aucune copie hors ligne ; envoi après confirmation.
struct EcranEnvoiInfirmerie: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme = ""
    @State private var decalage = 0
    @State private var version = 0
    @State private var choisi: EleveLigne?
    @State private var urgent = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var info: String?
    @State private var infirmerie: [String] = []

    var body: some View {
        List {
            if let i = info { Section { Text(i).accessibilityAddTraits(.updatesFrequently) } }
            if let e = erreur { Section { MessageErreur(texte: e) } }
            if !infirmerie.isEmpty { Section { CarteInfirmerie(lignes: infirmerie) } }
            Section {
                TextField("Nom ou prénom de l'élève", text: $saisie)
                    .textInputAutocapitalization(.words)
                    .autocorrectionDisabled()
                if !FicheEleve.termeRecevable(saisie) { Text("Au moins deux caractères.").font(Academie.police(.caption)).foregroundStyle(.red) }
                Button("Rechercher") {
                    if FicheEleve.termeRecevable(saisie) { terme = saisie.trimmingCharacters(in: .whitespaces); decalage = 0 }
                }
            }
            Chargeur(modele: modele, cle: "infirmerie-eleves|\(terme)|\(decalage)", charger: {
                do { return direct(try await modele.client!.listerEleves(terme, decalage: decalage)) }
                catch ErreurApi.interdit { return direct(EleveListe()) }
            }) { l, _ in
                Text(FicheEleve.resume(l)).font(Academie.police(.subheadline))
                ForEach(l.eleves) { e in
                    HStack {
                        Ligne(titre: FicheEleve.nomComplet(e), detail: e.classe)
                        Spacer()
                        Button("Envoyer") { erreur = nil; info = nil; urgent = false; choisi = e; confirmer = true }
                            .buttonStyle(.bordered)
                    }
                }
                HStack {
                    if l.decalage > 0 { Button("Précédents") { decalage = max(0, decalage - FicheEleve.page) } }
                    if FicheEleve.encore(l) { Button("Suivants") { decalage += FicheEleve.page } }
                }
                .buttonStyle(.bordered)
            }
            Section("Mes envois") {
                Chargeur(modele: modele, cle: "infirmerie-envois#\(version)", charger: {
                    direct(EnvoiInfirmerie.ordonner(try await modele.client!.mesEnvoisInfirmerie()))
                }) { l, recharger in
                    if l.isEmpty { Text("Aucun envoi récent.") }
                    ForEach(l) { e in
                        Ligne(titre: "\(e.eleveNom) : \(EnvoiInfirmerie.libelleStatut(e.statut))", detail: EnvoiInfirmerie.detail(e))
                    }
                    Button("Actualiser") { recharger() }
                }
            }
        }
        .navigationTitle("Envoyer à l'infirmerie")
        .task { infirmerie = await lignesInfirmerie(modele) }
        .masqueSiCapture()
        .sheet(isPresented: $confirmer) {
            NavigationStack {
                Form {
                    if let e = choisi {
                        Section {
                            Text(EnvoiInfirmerie.question(FicheEleve.nomComplet(e), urgent: urgent)).font(Academie.police(.headline))
                            Text("Aucun motif n'est demandé : l'infirmerie accueille l'élève. Vous retrouvez son billet de retour dans « Mes envois ».")
                            Toggle("Urgent", isOn: $urgent)
                            if urgent { Text(EnvoiInfirmerie.messageUrgent).font(Academie.police(.footnote)) }
                        }
                        Section {
                            Button("Envoyer") { Task { await envoyer(e) } }.disabled(envoi)
                        }
                    }
                }
                .navigationTitle("Confirmer")
                .navigationBarTitleDisplayMode(.inline)
                .toolbar { ToolbarItem(placement: .cancellationAction) { Button("Annuler") { confirmer = false } .disabled(envoi) } }
                .masqueSiCapture()
            }
            .interactiveDismissDisabled(envoi)
        }
    }

    @MainActor
    private func envoyer(_ e: EleveLigne) async {
        envoi = true
        erreur = nil
        let corps = EnvoiInfirmerieBody(eleveId: e.id, urgent: urgent)
        defer { envoi = false; confirmer = false; choisi = nil }
        do {
            let r = try await modele.cles.executer(EnvoiInfirmerie.intention(corps)) { (k: String) in try await modele.client!.envoyerInfirmerie(corps, cle: k) }
            info = EnvoiInfirmerie.info(r)
            version += 1
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = EnvoiInfirmerie.messageCoupure
            version += 1
        } catch {
            // « Infirmerie fermée », « déjà envoyé », module non activé : message du serveur, puis état relu.
            erreur = error.localizedDescription
            version += 1
        }
    }
}
#endif
