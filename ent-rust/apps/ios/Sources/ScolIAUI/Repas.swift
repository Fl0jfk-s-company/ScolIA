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
            if espace.profil == .eleve { Section { MonQrRepas(modele: modele) } }
            MenusDeLaSemaine(modele: modele, lundi: lundi)
            Section("Mes repas") {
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

private struct DroitDe: View {
    let modele: AppModele
    let eleveId: String
    let lundi: Date
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        Chargeur(modele: modele, cle: "droit-\(eleveId)-\(Restauration.iso(lundi))#\(version)", charger: {
            direct(try await ouvertSinon(SemaineDeRepas(lignes: [], choix: [])) {
                let c = modele.client!
                let du = Restauration.iso(lundi)
                let au = Restauration.iso(Restauration.ajouterJours(lundi, 4))
                let lignes = try await c.calendrierRepas(eleveId, du: du, au: au)
                let choix = try await ouvertSinon([ChoixDuJour]()) { try await c.choixRepas(eleveId, du: du, au: au) }
                return SemaineDeRepas(lignes: lignes, choix: choix)
            })
        }) { (s: SemaineDeRepas, _) in
            let lignes = s.lignes
            if let m = message { MessageErreur(texte: m) }
            if lignes.isEmpty { Text("Ni repas compté ni réservation possible cette semaine.") }
            ForEach(Array(lignes.enumerated()), id: \.offset) { _, l in
                LigneDeRepas(modele: modele, eleveId: eleveId, ligne: l) { retour in message = retour; version += 1 }
                if let c = Restauration.choixDe(s.choix, activiteId: l.activiteId, jour: l.jour) {
                    ChoisirPlat(modele: modele, eleveId: eleveId, choix: c) { retour in message = retour; version += 1 }
                }
            }
            Text("L'heure limite et les règles sont celles de l'établissement : le serveur confirme chaque demande.").font(Academie.police(.footnote))
        }
        JoursHabituels(modele: modele, eleveId: eleveId)
        PreferencesEtRemises(modele: modele, eleveId: eleveId, lundi: lundi)
    }
}

private struct SemaineDeRepas {
    let lignes: [JourRepas]
    let choix: [ChoixDuJour]
}

/// R4 : le plat du jour parmi ceux proposés. Sans choix, le plat par défaut est servi.
private struct ChoisirPlat: View {
    let modele: AppModele
    let eleveId: String
    let choix: ChoixDuJour
    let termine: (String?) -> Void
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading) {
            Text("Plat").font(Academie.police(.headline))
            ForEach(choix.plats, id: \.id) { p in
                if choix.modifiable && p.id != choix.choisi {
                    Button(Restauration.libellePlat(p, choix)) { choisir(p.id) }
                        .buttonStyle(.bordered)
                        .disabled(envoi)
                        .accessibilityIdentifier("plat-\(choix.jour)-\(p.id)")
                } else {
                    Text(Restauration.libellePlat(p, choix))
                }
            }
            Text(choix.modifiable ? Restauration.libelleLimite(choix.limite) : "Le choix du plat est clos.")
                .font(Academie.police(.footnote))
        }
    }

    private func choisir(_ platId: String) {
        envoi = true
        Task { @MainActor in
            let corps = ChoisirPlatBody(activiteId: choix.activiteId, jour: String(choix.jour.prefix(10)), platId: platId)
            let retour = await ecrireRepas(modele) {
                try await modele.cles.executer(Restauration.intentionChoix(eleveId, corps)) { k in
                    try await modele.client!.choisirPlatRepas(eleveId, corps, cle: k)
                }
            }
            envoi = false
            termine(retour)
        }
    }
}

private let joursCourts = ["Lun", "Mar", "Mer", "Jeu", "Ven", "Sam", "Dim"]

private func resumeJours(_ j: [Bool]) -> String {
    let v = zip(joursCourts, j).filter(\.1).map(\.0).joined(separator: ", ")
    return v.isEmpty ? "aucun jour" : v
}

/// RES-122 : les jours habituels, et la demande d'en changer à partir de lundi prochain (la restauration décide).
private struct JoursHabituels: View {
    let modele: AppModele
    let eleveId: String
    @State private var version = 0
    @State private var message: String?

    var body: some View {
        Chargeur(modele: modele, cle: "jours-\(eleveId)#\(version)", charger: {
            direct(try await ouvertSinon([JoursRepasEleve]()) { try await modele.client!.joursRepas(eleveId) })
        }) { (services: [JoursRepasEleve], _) in
            if let m = message { Text(m).font(Academie.police(.footnote)) }
            ForEach(services, id: \.activiteId) { s in
                ServiceDeRepas(modele: modele, eleveId: eleveId, service: s) { retour in
                    message = retour ?? "Demande envoyée à la restauration."
                    version += 1
                }
                .id("\(s.activiteId)#\(version)")
            }
        }
    }
}

private struct ServiceDeRepas: View {
    let modele: AppModele
    let eleveId: String
    let service: JoursRepasEleve
    let termine: (String?) -> Void
    @State private var choix: [Bool] = []
    @State private var envoi = false

    var body: some View {
        VStack(alignment: .leading) {
            Text("\(service.service) : \(resumeJours(service.jours))").font(Academie.police(.headline))
            if let d = service.demande { Text("Demande en attente : \(resumeJours(d.jours)).").font(Academie.police(.footnote)) }
            ForEach(Array(joursCourts.enumerated()), id: \.offset) { i, nom in
                if i < service.ouverts.count && service.ouverts[i] && i < choix.count {
                    Toggle(nom, isOn: $choix[i]).accessibilityIdentifier("jour-repas-\(service.activiteId)-\(i)")
                }
            }
            if !choix.isEmpty && choix != service.jours {
                Button("Demander à partir de lundi prochain") { demander() }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("demande-jours-\(service.activiteId)")
            }
        }
        .onAppear { if choix.isEmpty { choix = service.jours } }
    }

    private func demander() {
        let lundiProchain = Restauration.ajouterJours(Restauration.lundi(Date()), 7)
        let corps = DemandeJoursBody(activiteId: service.activiteId, jours: choix, aPartirDe: Restauration.iso(lundiProchain))
        envoi = true
        Task { @MainActor in
            let erreur = await ecrireRepas(modele) {
                try await modele.cles.executer("jours-repas:\(eleveId):\(corps.activiteId):\(corps.jours):\(corps.aPartirDe)") { k in
                    try await modele.client!.demanderJoursRepas(eleveId, corps, cle: k)
                }
            }
            envoi = false
            termine(erreur)
        }
    }
}

private struct LigneDeRepas: View {
    let modele: AppModele
    let eleveId: String
    let ligne: JourRepas
    let termine: (String?) -> Void
    @State private var dialogue = false
    @State private var envoi = false

    var body: some View {
        let jour = Restauration.date(ligne.jour).map(Restauration.libelleJour) ?? ligne.jour
        let etat = ligne.reservationId != nil ? "Réservé" : (ligne.statut == "rien" ? "Non réservé" : Restauration.libelleStatut(ligne.statut))
        VStack(alignment: .leading) {
            Ligne(titre: "\(jour) · \(ligne.service)", detail: ligne.explication.isEmpty ? etat : ligne.explication, droite: etat)
            if let l = ligne.limite { Text(Restauration.libelleLimite(l)).font(Academie.police(.footnote)) }
            if ligne.peutReserver {
                Button("Réserver") { reserver() }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("reserver-\(ligne.jour)-\(ligne.activiteId)")
            }
            if let id = ligne.reservationId, ligne.peutAnnulerReservation {
                Button("Annuler la réservation") { annulerReservation(id) }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("annule-reservation-\(id)")
            }
            if ligne.peutPrevenir {
                Button("Ne mangera pas") { dialogue = true }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("dispense-\(ligne.jour)-\(ligne.activiteId)")
            }
            if let id = ligne.dispenseId, ligne.peutReprendre {
                Button("Finalement, mangera") { reprendre(id) }
                    .buttonStyle(.bordered).disabled(envoi)
                    .accessibilityIdentifier("annule-\(id)")
            }
        }
        .sheet(isPresented: $dialogue) {
            ChoixCause(titre: "Dispense du \(jour)", activite: ligne.service) { cause in
                dialogue = false
                if let cause { poser(cause) }
            }
        }
    }

    private func ecrire(_ action: @escaping () async throws -> String?) {
        envoi = true
        Task { @MainActor in
            var refus: String?
            let erreur = await ecrireRepas(modele) { refus = try await action() }
            envoi = false
            termine(erreur ?? refus)
        }
    }

    private func reserver() {
        let corps = ReserverRepasBody(activiteId: ligne.activiteId, jours: [String(ligne.jour.prefix(10))])
        ecrire {
            Restauration.refusReservation(try await modele.cles.executer(Restauration.intentionReservation(eleveId, corps)) { k in
                try await modele.client!.reserverRepas(eleveId, corps, cle: k)
            })
        }
    }

    private func annulerReservation(_ id: String) {
        ecrire {
            try await modele.cles.executer(Restauration.intentionAnnulationReservation(eleveId, id)) { k in
                try await modele.client!.annulerReservationRepas(eleveId, id, cle: k)
            }
            return nil
        }
    }

    private func poser(_ cause: String) {
        let corps = Restauration.corpsDispense(ligne.activiteId, ligne.jour, cause)
        ecrire {
            _ = try await modele.cles.executer(Restauration.intentionDispense(eleveId, corps)) { k in
                try await modele.client!.poserDispenseRepas(eleveId, corps, cle: k)
            }
            return nil
        }
    }

    private func reprendre(_ id: String) {
        ecrire {
            _ = try await modele.cles.executer(Restauration.intentionAnnulation(eleveId, id)) { k in
                try await modele.client!.annulerDispenseRepas(eleveId, id, cle: k)
            }
            return nil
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
