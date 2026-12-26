#if os(iOS)
import ScolIACore
import SwiftUI

let ecranFicheRentree = EcranDeclare(.ficheRentree) { EcranFicheRentree(modele: $0.modele) }

// « Fiche de rentrée » (socle 4, A8, famille), miroir de `FicheRentree.kt` (Android) : pour chaque section, « rien n'a changé » en un
// geste ou « ça a changé » avec une remarque, puis envoi de la fiche. Le serveur décide de tout et revérifie l'envoi. Données
// personnelles : jamais en cache hors ligne.

private struct Correction: Identifiable {
    let ficheId: String
    let section: String
    var id: String { ficheId + "/" + section }
}

struct EcranFicheRentree: View {
    let modele: AppModele
    @State private var correction: Correction?
    @State private var texte = ""
    @State private var envoi = false
    @State private var message: String?
    @State private var erreur: String?

    var body: some View {
        List {
            Chargeur(modele: modele, cle: "fiche-rentree", charger: {
                Lecture(valeur: FicheRentreeMobile.trier(try await modele.client!.mesFichesRentree()), horsLigne: false, horodatage: Date())
            }) { fiches, recharger in
                Section {
                    if let e = erreur { MessageErreur(texte: e) }
                    if let m = message { Text(m) }
                    if fiches.isEmpty { Text(FicheRentreeMobile.aucune) }
                }
            .sheet(item: $correction) { c in
                NavigationStack {
                    Form {
                        Section(FicheRentreeMobile.libelleSection(c.section)) {
                            TextField("Qu'est-ce qui a changé ?", text: $texte, axis: .vertical).lineLimit(3...8)
                            Text(FicheRentreeMobile.aideChange).font(Academie.police(.footnote))
                            if let e = erreur { MessageErreur(texte: e) }
                        }
                    }
                    .navigationTitle("Ça a changé")
                    .interactiveDismissDisabled(envoi)
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Retour") { correction = nil }.disabled(envoi) }
                        ToolbarItem(placement: .confirmationAction) {
                            Button("Enregistrer") { Task { await modifie(c, recharger) } }
                                .disabled(envoi || FicheRentreeMobile.modifie(texte) == nil)
                        }
                    }
                }
            }
                ForEach(fiches) { f in
                    let editable = FicheRentreeMobile.modifiable(f)
                    Section("Rentrée \(f.anneeScolaire)") {
                        Text("Pour : \(FicheRentreeMobile.libelleEnfants(f.enfants)). État : \(FicheRentreeMobile.libelleEtat(f.etat)).")
                        if let m = f.message, !m.isEmpty { Text(m).font(Academie.police(.callout)) }
                        ForEach(f.sections, id: \.section) { s in
                            VStack(alignment: .leading, spacing: 4) {
                                Text(FicheRentreeMobile.libelleSection(s.section)).font(Academie.police(.headline))
                                Text(FicheRentreeMobile.resumeSection(s)).font(Academie.police(.callout))
                                if editable {
                                    // Deux boutons sur une même ligne de liste : sans ce style, un toucher les déclencherait tous les deux.
                                    Button("Rien n'a changé") { Task { await inchange(f, s, recharger) } }.buttonStyle(.borderless).disabled(envoi)
                                    Button("Ça a changé") { erreur = nil; message = nil; texte = s.remarque ?? ""; correction = Correction(ficheId: f.id, section: s.section) }.buttonStyle(.borderless).disabled(envoi)
                                }
                            }
                        }
                        if editable {
                            Text(FicheRentreeMobile.resumeRestant(f)).font(Academie.police(.callout))
                            Button("Envoyer la fiche") { Task { await envoyer(f, recharger) } }
                                .disabled(envoi || !FicheRentreeMobile.peutEnvoyer(f))
                        }
                    }
                }
            }
        }
        .navigationTitle("Fiche de rentrée")
        .masqueSiCapture()
    }

    @MainActor
    private func inchange(_ f: FicheRentree, _ s: SectionFiche, _ recharger: () -> Void) async {
        await agir(FicheRentreeMobile.reponseEnregistree, recharger) {
            _ = try await modele.cles.executer(FicheRentreeMobile.intentionRepondre(f.id, s.section, FicheRentreeMobile.inchange), famille: FicheRentreeMobile.familleRepondre(f.id, s.section)) { (k: String) async throws -> FicheRentree in
                try await modele.client!.repondreSectionFiche(f.id, s.section, FicheRentreeMobile.inchange, cle: k)
            }
        }
    }

    @MainActor
    private func modifie(_ c: Correction, _ recharger: () -> Void) async {
        guard let corps = FicheRentreeMobile.modifie(texte) else { return }
        await agir(FicheRentreeMobile.reponseEnregistree, recharger) {
            _ = try await modele.cles.executer(FicheRentreeMobile.intentionRepondre(c.ficheId, c.section, corps), famille: FicheRentreeMobile.familleRepondre(c.ficheId, c.section)) { (k: String) async throws -> FicheRentree in
                try await modele.client!.repondreSectionFiche(c.ficheId, c.section, corps, cle: k)
            }
        }
    }

    @MainActor
    private func envoyer(_ f: FicheRentree, _ recharger: () -> Void) async {
        await agir(FicheRentreeMobile.envoyee, recharger) {
            _ = try await modele.cles.executer(FicheRentreeMobile.intention("envoyer", f.id)) { (k: String) async throws -> FicheRentree in
                try await modele.client!.envoyerFicheRentree(f.id, cle: k)
            }
        }
    }

    @MainActor
    private func agir(_ succes: String, _ recharger: () -> Void, _ action: () async throws -> Void) async {
        envoi = true
        erreur = nil
        message = nil
        // Après un échec, la correction reste ouverte avec son texte : rien n'est à réécrire.
        defer { envoi = false }
        do {
            try await action()
            message = succes
            correction = nil
            recharger()
        } catch ErreurApi.nonAuthentifie {
            correction = nil
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            correction = nil
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
