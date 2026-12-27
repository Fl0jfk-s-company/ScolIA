#if os(iOS)
import ScolIACore
import SwiftUI

let ecranRepas = EcranDeclare(.repas) { EcranRepas(modele: $0.modele, me: $0.me, espace: $0.espace) }

// Restauration (socle 40), miroir de `Repas.kt` : menus publiés de la semaine, puis droit au repas de l'élève ou de
// l'enfant (R1) et dispenses (R0). Le serveur décide de tout (heure limite, horizon, droit). Allergènes : les 14 du menu,
// « non renseigné » jamais lu « sans allergène » ; le filtre personnel reste sur l'appareil. Droit et dispenses ne passent pas par le cache hors ligne.

private func direct<T>(_ v: T) -> Lecture<T> { Lecture(valeur: v, horsLigne: false, horodatage: Date()) }

private func ouvertSinon<T>(_ vide: T, _ lire: () async throws -> T) async throws -> T {
    do { return try await lire() } catch ErreurApi.interdit { return vide } catch ErreurApi.introuvable { return vide }
}

struct EcranRepas: View {
    let modele: AppModele
    let me: Me
    let espace: Espace
    @State private var lundi = Restauration.lundi(Date())

    var body: some View {
        List {
            Section {
                HStack {
                    Button("Semaine précédente") { lundi = Restauration.ajouterJours(lundi, -7) }.accessibilityIdentifier("semaine-precedente")
                    Spacer()
                    Button("Semaine suivante") { lundi = Restauration.ajouterJours(lundi, 7) }.accessibilityIdentifier("semaine-suivante")
                }
                .buttonStyle(.bordered)
            }
            MenusDeLaSemaine(modele: modele, lundi: lundi)
            Section("Mon droit au repas") {
                switch espace.profil {
                case .eleve:
                    if let id = me.eleveId { DroitDe(modele: modele, eleveId: id, lundi: lundi) } else { Text("Compte élève non lié.") }
                case .famille:
                    AvecEnfants(modele: modele) { e in DroitDe(modele: modele, eleveId: e.id, lundi: lundi) }
                case .personnel:
                    Text("Information non disponible.")
                }
            }
        }
        .navigationTitle("Repas")
    }
}

private struct DonneesMenus {
    let menus: [MenuCantine]
    let allergenes: [AllergenesMenu]
}

/// Menus de la semaine avec leurs allergènes. Le filtre personnel (« signaler les plats contenant du lait ») est gardé
/// **sur cet appareil seulement** (R-RS17) : il n'est jamais envoyé au serveur.
private struct MenusDeLaSemaine: View {
    let modele: AppModele
    let lundi: Date
    @AppStorage("filtre_allergenes") private var filtreTexte = ""
    @State private var ouvert = false

    private var filtre: Set<String> { Restauration.filtreDepuisTexte(filtreTexte) }

    var body: some View {
        let vendredi = Restauration.ajouterJours(lundi, 4)
        Section("Menus du \(Restauration.libelleJour(lundi)) au \(Restauration.libelleJour(vendredi))") {
            Button(filtre.isEmpty ? "Signaler des allergènes" : "Allergènes signalés : \(filtre.count)") { ouvert.toggle() }
                .accessibilityIdentifier("filtre-allergenes")
            if ouvert {
                Text("Ce choix reste sur ce téléphone : l'établissement ne le sait pas.").font(Academie.police(.footnote))
                ForEach(Restauration.allergenes, id: \.self) { a in
                    Button {
                        var f = filtre
                        if f.contains(a) { f.remove(a) } else { f.insert(a) }
                        filtreTexte = Restauration.filtreVersTexte(f)
                    } label: {
                        HStack {
                            Text(Restauration.libelleAllergene(a))
                            Spacer()
                            if filtre.contains(a) { Image(systemName: "checkmark") }
                        }
                    }
                    .accessibilityIdentifier("filtre-\(a)")
                }
            }
            Chargeur(modele: modele, cle: "menus-\(Restauration.iso(lundi))", charger: {
                direct(try await ouvertSinon(DonneesMenus(menus: [], allergenes: [])) {
                    let c = modele.client!
                    let menus = try await c.menusCantine(debut: Restauration.iso(lundi), fin: Restauration.iso(vendredi))
                    let al = (try? await c.allergenesMenus(debut: Restauration.iso(lundi), fin: Restauration.iso(vendredi))) ?? []
                    return DonneesMenus(menus: menus, allergenes: al)
                })
            }) { (d: DonneesMenus, _) in
                ForEach(Restauration.joursOuvres(lundi), id: \.self) { j in
                    if let m = Restauration.menuDuJour(d.menus, j) {
                        let plats = Restauration.lignes(m).map(\.1).joined(separator: " · ")
                        VStack(alignment: .leading) {
                            Ligne(titre: Restauration.libelleJour(j), detail: plats.isEmpty ? "Menu non publié" : plats)
                            if !m.notes.isEmpty { Text(m.notes).font(Academie.police(.footnote)) }
                            AllergenesDuJour(menu: Restauration.allergenesDuJour(d.allergenes, j), filtre: filtre)
                        }
                    } else {
                        Ligne(titre: Restauration.libelleJour(j), detail: "Menu non publié")
                    }
                }
            }
        }
    }
}

private struct AllergenesDuJour: View {
    let menu: AllergenesMenu?
    let filtre: Set<String>

    var body: some View {
        if let menu {
            let signales = Set(Restauration.lignesASignaler(menu, filtre: filtre).map(\.ligne))
            ForEach(menu.lignes, id: \.ligne) { l in
                let texte = "\(Restauration.libelleLigne(l.ligne)) : \(Restauration.texteAllergenes(l))"
                if signales.contains(l.ligne) {
                    Text("⚠ \(texte)").font(Academie.police(.footnote)).foregroundStyle(.red)
                } else {
                    Text(texte).font(Academie.police(.footnote))
                }
            }
        } else {
            Text("Allergènes non renseignés").font(Academie.police(.footnote))
        }
    }
}

private struct DonneesDroit {
    let droits: [LigneDroitRepas]
    let dispenses: [DispenseRepas]
    let activites: [ActiviteRepas]
}

private struct DroitDe: View {
    let modele: AppModele
    let eleveId: String
    let lundi: Date
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        Chargeur(modele: modele, cle: "droit-\(eleveId)-\(Restauration.iso(lundi))#\(version)", charger: {
            direct(try await ouvertSinon(DonneesDroit(droits: [], dispenses: [], activites: [])) {
                let c = modele.client!
                return DonneesDroit(droits: try await c.droitsRepas(eleveId, du: Restauration.iso(lundi), au: Restauration.iso(Restauration.ajouterJours(lundi, 4))),
                                    dispenses: try await c.dispensesRepas(eleveId),
                                    activites: try await c.activitesRepas())
            })
        }) { (d: DonneesDroit, _) in
            if let m = message { MessageErreur(texte: m) }
            if d.droits.isEmpty { Text("Aucun droit au repas à afficher pour cette semaine.") }
            ForEach(Array(d.droits.enumerated()), id: \.offset) { _, l in
                LigneDeDroit(modele: modele, eleveId: eleveId, ligne: l, donnees: d) { retour in message = retour; version += 1 }
            }
            Text("L'heure limite et les règles sont celles de l'établissement : le serveur confirme chaque demande.").font(Academie.police(.footnote))
        }
    }
}

private struct LigneDeDroit: View {
    let modele: AppModele
    let eleveId: String
    let ligne: LigneDroitRepas
    let donnees: DonneesDroit
    let termine: (String?) -> Void
    @State private var dialogue = false
    @State private var envoi = false

    var body: some View {
        let activite = donnees.activites.first { $0.id == ligne.activiteId }?.libelle ?? "Repas"
        let jour = Restauration.date(ligne.jour)
        let dispense = Restauration.dispenseDuJour(donnees.dispenses, activiteId: ligne.activiteId, jour: ligne.jour)
        VStack(alignment: .leading) {
            Ligne(titre: "\(jour.map(Restauration.libelleJour) ?? ligne.jour) · \(activite)",
                  detail: ligne.explication.isEmpty ? Restauration.libelleStatut(ligne.statut) : ligne.explication,
                  droite: Restauration.libelleStatut(ligne.statut))
            if let dispense {
                Text("Dispense posée : \(Restauration.libelleCause(dispense.cause))").font(Academie.police(.footnote))
                Button("Annuler la dispense") { annuler(dispense) }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("annule-\(dispense.id)")
            } else if ligne.statut == "du", let jour, Restauration.iso(jour) >= Restauration.iso(Date()) {
                Button("Ne mangera pas") { dialogue = true }
                    .buttonStyle(.bordered)
                    .accessibilityIdentifier("dispense-\(ligne.jour)-\(ligne.activiteId)")
            }
        }
        .sheet(isPresented: $dialogue) {
            ChoixCause(titre: "Dispense du \(jour.map(Restauration.libelleJour) ?? ligne.jour)", activite: activite) { cause in
                dialogue = false
                if let cause { poser(cause) }
            }
        }
    }

    private func poser(_ cause: String) {
        envoi = true
        let corps = Restauration.corpsDispense(ligne.activiteId, ligne.jour, cause)
        Task { @MainActor in
            let retour = await ecrireRepas(modele) {
                _ = try await modele.cles.executer(Restauration.intentionDispense(eleveId, corps)) { k in
                    try await modele.client!.poserDispenseRepas(eleveId, corps, cle: k)
                }
            }
            envoi = false
            termine(retour)
        }
    }

    private func annuler(_ d: DispenseRepas) {
        envoi = true
        Task { @MainActor in
            let retour = await ecrireRepas(modele) {
                _ = try await modele.cles.executer(Restauration.intentionAnnulation(eleveId, d.id)) { k in
                    try await modele.client!.annulerDispenseRepas(eleveId, d.id, cle: k)
                }
            }
            envoi = false
            termine(retour)
        }
    }
}

/// Aucun texte libre : la cause est choisie dans la liste.
private struct ChoixCause: View {
    let titre: String
    let activite: String
    let fin: (String?) -> Void
    @State private var cause: String?

    var body: some View {
        NavigationStack {
            Form {
                Section(activite) {
                    ForEach(Restauration.causesFamille, id: \.self) { c in
                        Button {
                            cause = c
                        } label: {
                            HStack {
                                Text(Restauration.libelleCause(c))
                                Spacer()
                                if c == cause { Image(systemName: "checkmark") }
                            }
                        }
                        .accessibilityIdentifier("cause-\(c)")
                    }
                }
                Text("Aucun texte libre : la cause est choisie dans la liste.").font(Academie.police(.footnote))
            }
            .navigationTitle(titre)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) { Button("Annuler") { fin(nil) } }
                ToolbarItem(placement: .confirmationAction) { Button("Confirmer") { fin(cause) }.disabled(cause == nil) }
            }
        }
    }
}

/// Écriture : session perdue, appli trop ancienne, sinon le message du serveur (`nil` : réussi).
@MainActor
private func ecrireRepas(_ modele: AppModele, _ action: () async throws -> Void) async -> String? {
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
#endif
