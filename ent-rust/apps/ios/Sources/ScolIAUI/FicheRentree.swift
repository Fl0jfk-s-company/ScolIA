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
                Group {
                    Section {
                        if let e = erreur { MessageErreur(texte: e) }
                        if let m = message { Text(m) }
                        if fiches.isEmpty { Text(FicheRentreeMobile.aucune) }
                    }
                    ForEach(fiches) { f in
                        let editable = FicheRentreeMobile.modifiable(f)
                        Section("Rentrée \(f.anneeScolaire)") {
                            Text("Pour : \(FicheRentreeMobile.libelleEnfants(f.enfants)). État : \(FicheRentreeMobile.libelleEtat(f.etat)).")
                            if let m = f.message, !m.isEmpty { Text(m).font(.callout) }
                            ForEach(f.sections, id: \.section) { s in
                                VStack(alignment: .leading, spacing: 4) {
                                    Text(FicheRentreeMobile.libelleSection(s.section)).font(.headline)
                                    Text(FicheRentreeMobile.resumeSection(s)).font(.callout)
                                    if editable {
                                        Button("Rien n'a changé") { Task { await inchange(f, s, recharger) } }.disabled(envoi)
                                        Button("Ça a changé") { texte = s.remarque ?? ""; correction = Correction(ficheId: f.id, section: s.section) }.disabled(envoi)
                                    }
                                }
                            }
                            if editable {
                                Text(FicheRentreeMobile.resumeRestant(f)).font(.callout)
                                Button("Envoyer la fiche") { Task { await envoyer(f, recharger) } }
                                    .disabled(envoi || !FicheRentreeMobile.peutEnvoyer(f))
                            }
                        }
                    }
                }
                .sheet(item: $correction) { c in
                    NavigationStack {
                        Form {
                            Section(FicheRentreeMobile.libelleSection(c.section)) {
                                TextField("Qu'est-ce qui a changé ?", text: $texte, axis: .vertical).lineLimit(3...8)
                                Text(FicheRentreeMobile.aideChange).font(.footnote)
                            }
                        }
                        .navigationTitle("Ça a changé")
                        .toolbar {
                            ToolbarItem(placement: .cancellationAction) { Button("Retour") { correction = nil } }
                            ToolbarItem(placement: .confirmationAction) {
                                Button("Enregistrer") { Task { await modifie(c, recharger) } }
                                    .disabled(envoi || FicheRentreeMobile.modifie(texte) == nil)
                            }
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
            _ = try await modele.cles.executer(FicheRentreeMobile.intention("repondre", "\(f.id):\(s.section):inchange")) { (k: String) async throws -> FicheRentree in
                try await modele.client!.repondreSectionFiche(f.id, s.section, FicheRentreeMobile.inchange, cle: k)
            }
        }
    }

    @MainActor
    private func modifie(_ c: Correction, _ recharger: () -> Void) async {
        guard let corps = FicheRentreeMobile.modifie(texte) else { return }
        await agir(FicheRentreeMobile.reponseEnregistree, recharger) {
            _ = try await modele.cles.executer(FicheRentreeMobile.intention("repondre", "\(c.ficheId):\(c.section):modifie")) { (k: String) async throws -> FicheRentree in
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
        defer { envoi = false; correction = nil }
        do {
            try await action()
            message = succes
            recharger()
        } catch ErreurApi.nonAuthentifie {
            modele.sessionPerdue()
        } catch ErreurApi.appliTropAncienne(let m) {
            modele.miseAJourRequise = m
        } catch {
            erreur = error.localizedDescription
        }
    }
}
#endif
