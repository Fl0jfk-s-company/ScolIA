package fr.scolia.mobile.app.ecrans

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AccueilMobile
import fr.scolia.mobile.core.AgendaMobile
import fr.scolia.mobile.core.ElementAgenda
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.EtatConnexion
import fr.scolia.mobile.core.EvenementAgenda
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.PieceTravail
import fr.scolia.mobile.core.Profil
import fr.scolia.mobile.core.ReponseAgenda
import fr.scolia.mobile.core.TravailAFaire
import fr.scolia.mobile.core.agenda
import fr.scolia.mobile.core.changementsEdt
import fr.scolia.mobile.core.evenementAgenda
import fr.scolia.mobile.core.marquerTravailFait
import fr.scolia.mobile.core.octetsPieceTravail
import fr.scolia.mobile.core.repondreCoupon
import fr.scolia.mobile.core.repondreInvitation
import fr.scolia.mobile.core.travauxAFaire
import kotlinx.coroutines.launch
import java.time.LocalDate

/** Déclaration de l'écran « Agenda » (une ligne dans [RegistreEcrans]). */
val ecranCalendrier = EcranDeclare(fr.scolia.mobile.core.AgendaMobile.MODULE) { m, c, _ -> EcranCalendrier(m, c) }

/** Aucune de ces lectures ne passe par le cache hors ligne : rendez-vous et convocations touchent à la vie privée. */
private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

// ---------- Agenda (socle 19) ----------

/**
 * Agenda : événements, rendez-vous, cours et échéances des quatorze prochains jours, déjà minimisés par le serveur
 * (R-AG5). La famille voit l'agenda de l'enfant choisi ; un événement publié se détaille et reçoit une réponse
 * (« Je viens », « Peut-être », « Je ne viens pas »). Créer, publier ou annuler : sur le web (D-003).
 */
@Composable
fun EcranCalendrier(modele: AppModele, c: EtatConnexion.Connecte) {
    when (c.espace.profil) {
        Profil.FAMILLE -> AvecEnfants(modele, "emploi_du_temps") { e -> Calendrier(modele, e.id) }
        Profil.ELEVE -> Calendrier(modele, null)
        else -> {
            // Personnel : la réservation de salles part de l'agenda (le serveur juge les droits).
            var salles by remember { mutableStateOf(false) }
            var accueil by remember { mutableStateOf(false) }
            // Le bouton « Accueil du jour » n'est montré qu'à qui en a le droit ; le serveur le revérifie.
            val aLAccueil by produceState(false) {
                value = runCatching { modele.client!!.mesDroits().any { it.action == AccueilMobile.DROIT } }.getOrDefault(false)
            }
            if (salles) {
                EcranSalles(modele) { salles = false }
            } else if (accueil) {
                EcranAccueilJour(modele) { accueil = false }
            } else {
                Column {
                    TextButton(onClick = { salles = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("agenda-salles")) {
                        Text("Réserver une salle")
                    }
                    if (aLAccueil) {
                        TextButton(onClick = { accueil = true }, modifier = Modifier.heightIn(min = 48.dp).testTag("agenda-accueil")) {
                            Text("Accueil du jour")
                        }
                    }
                    Calendrier(modele, null)
                }
            }
        }
    }
}

@Composable
private fun Calendrier(modele: AppModele, eleveId: String?) {
    var ouvert by remember(eleveId) { mutableStateOf<ElementAgenda?>(null) }
    var version by remember { mutableIntStateOf(0) }
    val courant = ouvert
    if (courant != null) {
        DetailEvenement(modele, courant, retour = { ouvert = null; version++ })
        return
    }
    val client = modele.client!!
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Titre("Agenda")
        Chargeur(listOf(eleveId, version), modele::sessionPerdue, {
            val (du, au) = AgendaMobile.plage(LocalDate.now())
            direct(client.agenda(du, au, eleveId))
        }) { vue, _ ->
            AgendaMobile.sourcesAbsentes(vue)?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.testTag("agenda-sources")) }
            val jours = AgendaMobile.parJour(vue)
            if (jours.isEmpty()) Text("Rien de prévu dans les ${AgendaMobile.JOURS_AFFICHES} prochains jours.")
            jours.forEach { (jour, elements) ->
                Text(
                    AgendaMobile.titreJour(jour),
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.padding(top = 8.dp).semantics { heading() },
                )
                elements.forEach { e ->
                    val ouvrable = AgendaMobile.ouvrable(e)
                    Ligne(
                        e.titre,
                        AgendaMobile.detailLigne(e).ifBlank { null },
                        AgendaMobile.libelleNature(e.source).takeIf { e.source != "evenements" },
                        if (ouvrable) Modifier.clickable(role = Role.Button) { ouvert = e }.testTag("agenda-${e.id}") else Modifier,
                    )
                    HorizontalDivider()
                }
            }
        }
    }
}

@Composable
private fun DetailEvenement(modele: AppModele, element: ElementAgenda, retour: () -> Unit) {
    val client = modele.client!!
    val id = element.id!!
    var maj by remember(id) { mutableStateOf<EvenementAgenda?>(null) }
    var erreur by remember(id) { mutableStateOf<String?>(null) }
    var envoi by remember(id) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    fun lancer(intention: String, famille: String, appel: suspend (String) -> EvenementAgenda) = portee.launch {
        erreur = null
        envoi = true
        try {
            maj = modele.cles.executer(intention, famille = famille) { k -> appel(k) }
        } catch (e: ErreurApi.NonAuthentifie) {
            modele.sessionPerdue()
        } catch (e: ErreurApi.AppliTropAncienne) {
            MiseAJour.exiger(e.message)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            erreur = e.message
        } finally {
            envoi = false
        }
    }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TextButton(onClick = retour, modifier = Modifier.heightIn(min = 48.dp)) { Text("‹ Agenda") }
        Chargeur(id, modele::sessionPerdue, { direct(client.evenementAgenda(id)) }) { charge, _ ->
            val e = maj ?: charge
            Titre(e.titre)
            if (e.statut == "annule") {
                Text("Événement annulé" + (e.motifAnnulation?.takeIf { it.isNotBlank() }?.let { " : $it" } ?: ""), color = MaterialTheme.colorScheme.error)
            }
            Text(
                listOfNotNull(
                    AgendaMobile.titreJour(e.jour),
                    AgendaMobile.horaire(e.journeeEntiere, e.jour, e.jourFin, e.heureDebut, e.heureFin).ifBlank { null },
                    e.lieu?.takeIf { it.isNotBlank() },
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodyLarge,
            )
            e.organisateurNom?.takeIf { it.isNotBlank() }?.let { Text("Organisé par $it") }
            e.description?.takeIf { it.isNotBlank() }?.let { Text(it) }
            if (e.nbOui + e.nbNon + e.nbPeutEtre + e.nbEnAttente > 0) {
                Text("${e.nbOui} oui · ${e.nbPeutEtre} peut-être · ${e.nbNon} non · ${e.nbEnAttente} en attente", color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            MessageErreur(erreur)
            if (AgendaMobile.peutRepondre(e)) {
                Text(AgendaMobile.libelleReponse(e.maReponse) ?: "Votre réponse", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite })
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
                    ReponseAgenda.entries.forEach { r ->
                        val choisie = e.maReponse == r.code
                        val action = {
                            if (!envoi) lancer(AgendaMobile.intentionReponse(id, r), "agenda-reponse:$id:") { k -> client.repondreInvitation(id, r, k) }
                            Unit
                        }
                        val modif = Modifier.weight(1f).heightIn(min = 48.dp).semantics {
                            contentDescription = r.libelle
                            stateDescription = if (choisie) "choisie" else "non choisie"
                        }.testTag("reponse-${r.code}")
                        if (choisie) Button(onClick = action, enabled = !envoi, modifier = modif) { Text(r.libelle) }
                        else OutlinedButton(onClick = action, enabled = !envoi, modifier = modif) { Text(r.libelle) }
                    }
                }
            }
            e.coupon?.takeIf { AgendaMobile.peutRepondre(e) }?.let { k ->
                Text(k.question, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 8.dp))
                k.choix.forEachIndexed { i, libelle ->
                    val n = i + 1
                    val choisi = k.monChoix == n
                    val action = {
                        if (!envoi) lancer(AgendaMobile.intentionCoupon(id, n), "agenda-coupon:$id:") { cle -> client.repondreCoupon(id, n, cle) }
                        Unit
                    }
                    val modif = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("coupon-$n")
                    if (choisi) Button(onClick = action, enabled = !envoi, modifier = modif) { Text("✓ $libelle") }
                    else OutlinedButton(onClick = action, enabled = !envoi, modifier = modif) { Text(libelle) }
                }
            }
        }
    }
}

// ---------- Cahier de textes : à faire (socle 20) ----------

/**
 * Travaux à faire des quatorze prochains jours. L'élève coche « fait » (le serveur refuse le compte d'une famille : elle
 * lit seulement) ; un travail à rendre en ligne se remet sur le web.
 */
@Composable
fun TravauxAFaire(modele: AppModele, eleveId: String?, peutCocher: Boolean) {
    val client = modele.client!!
    var erreur by remember(eleveId) { mutableStateOf<String?>(null) }
    var enCours by remember(eleveId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    var piece by remember(eleveId) { mutableStateOf<PieceTravail?>(null) }
    piece?.let { p ->
        BackHandler { piece = null }
        Visionneuse(modele, p.id, p.nom, p.mimeType, "Retour au travail", { client.octetsPieceTravail(p.id) }) { piece = null }
        return
    }
    var exercices by remember(eleveId) { mutableStateOf<String?>(null) }
    exercices?.let { id ->
        ExercicesDuTravail(modele, id) { exercices = null }
        return
    }
    Titre("À faire")
    MessageErreur(erreur)
    Chargeur(eleveId, modele::sessionPerdue, {
        val (du, au) = AgendaMobile.plage(LocalDate.now())
        direct(client.travauxAFaire(du, au, eleveId))
    }) { liste, recharger ->
        if (liste.isEmpty()) Text("Rien à faire pour les prochains jours.")
        AgendaMobile.trier(liste).forEach { a -> LigneTravail(a, peutCocher && !enCours, { piece = it }, if (peutCocher) { id -> exercices = id } else null) { fait ->
            enCours = true
            portee.launch {
                erreur = null
                try {
                    modele.cles.executer(AgendaMobile.intentionFait(a.travail.id, fait), famille = "cahier-fait:${a.travail.id}:") { k ->
                        client.marquerTravailFait(a.travail.id, fait, k)
                    }
                    recharger()
                } catch (e: ErreurApi.NonAuthentifie) {
                    modele.sessionPerdue()
                } catch (e: ErreurApi.AppliTropAncienne) {
                    MiseAJour.exiger(e.message)
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    erreur = e.message
                } finally {
                    enCours = false
                }
            }
        } }
    }
}

@Composable
private fun LigneTravail(a: TravailAFaire, peutCocher: Boolean, surPiece: (PieceTravail) -> Unit, surExercices: ((String) -> Unit)?, surFait: (Boolean) -> Unit) {
    val t = a.travail
    Row(
        Modifier.fillMaxWidth().heightIn(min = 48.dp).padding(vertical = 4.dp).let {
            if (peutCocher) it.toggleable(value = a.fait, role = Role.Checkbox, onValueChange = surFait) else it
        }.testTag("travail-${t.id}"),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (peutCocher) Checkbox(checked = a.fait, onCheckedChange = null)
        Column(Modifier.weight(1f).padding(start = if (peutCocher) 8.dp else 0.dp)) {
            Text("${t.matiereLibelle} · pour le ${dateFr(t.pourLe)}", style = MaterialTheme.typography.bodyLarge)
            val corps = listOf(t.titre, t.consigne).filter { it.isNotBlank() }.joinToString("\n")
            if (corps.isNotBlank()) Text(corps, color = MaterialTheme.colorScheme.onSurfaceVariant)
            AgendaMobile.detailTravail(a).takeIf { it.isNotBlank() }?.let { Text(it, style = MaterialTheme.typography.bodySmall) }
            if (AgendaMobile.remiseSurLeWeb(a)) Text("À rendre en ligne : ouvrez ScolIA sur un ordinateur.", style = MaterialTheme.typography.bodySmall)
        }
        if (a.fait) Text("Fait", style = MaterialTheme.typography.titleMedium)
    }
    val exercices = t.exercicesTravailId
    if (exercices != null && surExercices != null) {
        OutlinedButton(onClick = { surExercices(exercices) }, modifier = Modifier.heightIn(min = 48.dp).testTag("exercices-${t.id}")) {
            Text("Faire les exercices en ligne")
        }
    }
    t.pieces.forEach { p ->
        TextButton(onClick = { surPiece(p) }, modifier = Modifier.heightIn(min = 48.dp).testTag("piece-${p.id}")) {
            Text("Ouvrir ${p.nom}")
        }
    }
    HorizontalDivider()
}

// ---------- Emploi du temps : changements (socle 10) ----------

/** Cours annulés, remplacés, déplacés ou changés de salle dans les quatorze prochains jours (élève, famille). */
@Composable
fun ChangementsEdt(modele: AppModele, eleveId: String) {
    val client = modele.client!!
    Chargeur("changements-$eleveId", modele::sessionPerdue, {
        val (du, au) = AgendaMobile.plage(LocalDate.now())
        direct(client.changementsEdt(eleveId, du, au))
    }) { liste, _ ->
        val avenir = AgendaMobile.changementsAVenir(liste, LocalDate.now().toString())
        if (avenir.isNotEmpty()) {
            Card(Modifier.fillMaxWidth().padding(bottom = 8.dp).testTag("edt-changements")) {
                Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text("Changements à venir", style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { heading() })
                    avenir.take(6).forEach { ch ->
                        Text("${AgendaMobile.titreJour(ch.jour)} · ${AgendaMobile.libelleChangement(ch)}", style = MaterialTheme.typography.bodyLarge)
                        AgendaMobile.detailChangement(ch).takeIf { it.isNotBlank() }?.let { Text(it, color = MaterialTheme.colorScheme.onSurfaceVariant) }
                    }
                    if (avenir.size > 6) Text("et ${avenir.size - 6} autre(s) changement(s) : voir le web.", style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}
