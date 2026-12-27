#if os(iOS)
import ScolIACore
import SwiftUI

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

/// Écrire à la famille d'un élève (socle 16), miroir de `EcrireFamille.kt` : on choisit l'élève, l'appli montre **qui recevra
/// le message** (calculé par le serveur : un fil par foyer, exclusions jamais nommées), puis on écrit et on confirme.
/// Le serveur juge de nouveau à l'envoi. Rien en cache hors ligne.
struct EcranEcrireFamille: View {
    let modele: AppModele
    @State private var saisie = ""
    @State private var terme: String?

    var body: some View {
        List {
            Section {
                TextField("Nom ou prénom de l'élève", text: $saisie).autocorrectionDisabled()
                Button("Chercher") { terme = saisie.trimmingCharacters(in: .whitespaces) }
                    .disabled(saisie.trimmingCharacters(in: .whitespaces).isEmpty || !FicheEleve.termeRecevable(saisie))
            }
            if let q = terme {
                Chargeur(modele: modele, cle: "ecrire-eleves#\(q)", charger: { direct(try await modele.client!.listerEleves(q)) }) { liste, _ in
                    if liste.eleves.isEmpty { Text("Aucun élève trouvé.") }
                    ForEach(liste.eleves) { e in
                        NavigationLink { RedactionMessage(modele: modele, eleve: e) } label: {
                            VStack(alignment: .leading) {
                                Text(FicheEleve.nomComplet(e)).font(Academie.police(.headline))
                                if let c = e.classe { Text(c).font(Academie.police(.subheadline)).foregroundStyle(.secondary) }
                            }
                            .accessibilityElement(children: .combine)
                        }
                    }
                    if FicheEleve.encore(liste) { Text("Précisez votre recherche pour voir les autres résultats.") }
                }
            }
        }
        .navigationTitle("Écrire à une famille")
        .masqueSiCapture()
    }
}

private struct RedactionMessage: View {
    let modele: AppModele
    let eleve: EleveLigne
    @State private var sujet = ""
    @State private var message = ""
    @State private var tente = false
    @State private var confirmer = false
    @State private var envoi = false
    @State private var erreur: String?
    @State private var resultat: String?
    @State private var apercu: ApercuDestinataires?

    var body: some View {
        Form {
            if let r = resultat {
                Section { Text(r).font(Academie.police(.headline)).accessibilityAddTraits(.updatesFrequently) }
            } else {
                Chargeur(modele: modele, cle: "apercu#\(eleve.id)", charger: { direct(try await modele.client!.apercuDestinataires(eleve.id)) }) { a, _ in
                    Section {
                        Text(EcrireFamille.resume(a, prenomEleve: eleve.prenom))
                        if EcrireFamille.permis(a) {
                            ForEach(EcrireFamille.lignesDestinataires(a), id: \.self) { Text($0).foregroundStyle(.secondary) }
                            if let m = EcrireFamille.mentionExclus(a) { Text(m).foregroundStyle(.secondary) }
                        }
                    }
                    .onAppear { apercu = a }
                    if EcrireFamille.permis(a) {
                        Section {
                            TextField("Objet", text: $sujet)
                            TextField("Message", text: $message, axis: .vertical).lineLimit(5...15)
                            if tente, let e = EcrireFamille.erreur(sujet, message) { Text(e).foregroundStyle(.red) }
                            if let e = erreur { MessageErreur(texte: e) }
                            Button("Envoyer") {
                                tente = true
                                if EcrireFamille.erreur(sujet, message) == nil { confirmer = true }
                            }
                            .disabled(envoi)
                        }
                    }
                }
            }
        }
        .navigationTitle("Famille de \(eleve.prenom)")
        .navigationBarTitleDisplayMode(.inline)
        .masqueSiCapture()
        .confirmationDialog("Envoyer ce message ?", isPresented: $confirmer, titleVisibility: .visible) {
            Button("Envoyer") { Task { await envoyer() } }
        } message: {
            Text("« \(EcrireFamille.net(sujet)) » sera envoyé à : " + (apercu.map { EcrireFamille.lignesDestinataires($0).joined(separator: " ; ") } ?? "") + ".")
        }
    }

    @MainActor
    private func envoyer() async {
        envoi = true
        erreur = nil
        defer { envoi = false }
        do {
            let c = EcrireFamille.corps(eleveId: eleve.id, sujet: sujet, message: message)
            let ouvert = try await modele.cles.executer(EcrireFamille.intention(c)) { (k: String) async throws -> FilOuvert in
                try await modele.client!.ecrireALaFamille(c, cle: k)
            }
            resultat = EcrireFamille.libelleEnvoye(ouvert)
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch ErreurApi.horsLigne {
            erreur = EcrireFamille.messageCoupure
        } catch {
            erreur = error.localizedDescription
        }
    }
}

/// Écran du module (registre).
let ecranEcrireFamille = EcranDeclare(.ecrireFamille) { EcranEcrireFamille(modele: $0.modele) }
#endif
