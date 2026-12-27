package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.AppelEcole
import fr.scolia.mobile.core.ClasseDetailEcole
import fr.scolia.mobile.core.ClasseEcole
import fr.scolia.mobile.core.Ecole
import fr.scolia.mobile.core.EntreeEdition
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LivretPeriode
import fr.scolia.mobile.core.PageCahierJournal
import fr.scolia.mobile.core.SaisieAppel
import fr.scolia.mobile.core.apprecierLivretEcole
import fr.scolia.mobile.core.cahierJournal
import fr.scolia.mobile.core.classeEcole
import fr.scolia.mobile.core.cloturerAppelEcole
import fr.scolia.mobile.core.ecrireCahierJournal
import fr.scolia.mobile.core.equipeClasseEcole
import fr.scolia.mobile.core.livretEcole
import fr.scolia.mobile.core.mesClassesEcole
import fr.scolia.mobile.core.ouvrirAppelEcole
import fr.scolia.mobile.core.positionnerLivretEcole
import fr.scolia.mobile.core.rouvrirAppelEcole
import fr.scolia.mobile.core.rouvrirCahierJournal
import fr.scolia.mobile.core.saisirAppelEcole
import fr.scolia.mobile.core.tableauEcoles
import fr.scolia.mobile.core.viserCahierJournal
import fr.scolia.mobile.core.viserLivretEcole
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.LocalTime

/** Déclaration de l'écran du module « École » (une ligne dans [RegistreEcrans]). */
val ecranEcole = EcranDeclare(Ecole.MODULE) { m, c, _ -> EcranEcole(m, c.me.userId, Ecole.peutRouvrirAppel(c.me.role)) }

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

/**
 * Exécute une action du serveur avec le traitement commun des erreurs ; rend `null` en cas d'échec (le message est posé
 * par `surErreur`). Le serveur reste seul juge : un refus de droit (403) est dit tel quel.
 */
private suspend fun <T> garde(modele: AppModele, surErreur: (String?) -> Unit, bloc: suspend () -> T): T? {
    surErreur(null)
    return try {
        bloc()
    } catch (e: ErreurApi.NonAuthentifie) {
        modele.sessionPerdue()
        null
    } catch (e: ErreurApi.AppliTropAncienne) {
        MiseAJour.exiger(e.message)
        null
    } catch (e: kotlinx.coroutines.CancellationException) {
        throw e
    } catch (e: ErreurApi.HorsLigne) {
        surErreur(Ecole.MESSAGE_COUPURE)
        null
    } catch (e: Exception) {
        surErreur(e.message ?: "Action impossible.")
        null
    }
}

/** Menu déroulant simple : une valeur choisie parmi des codes, avec leur libellé. */
@Composable
private fun Choix(etiquette: String, valeur: String?, codes: List<String>, libelle: (String?) -> String, actif: Boolean = true, tag: String, surChoix: (String) -> Unit) {
    var ouvert by remember { mutableStateOf(false) }
    Column {
        OutlinedButton(
            onClick = { ouvert = true },
            enabled = actif,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag(tag),
        ) { Text("$etiquette : ${libelle(valeur)}") }
        DropdownMenu(expanded = ouvert, onDismissRequest = { ouvert = false }) {
            codes.forEach { code ->
                DropdownMenuItem(text = { Text(libelle(code)) }, onClick = { ouvert = false; surChoix(code) })
            }
        }
    }
}

/** Rangée de boutons exclusifs (le choisi est plein). */
@Composable
private fun Bascule(codes: List<String>, choisi: String?, libelle: (String) -> String, actif: Boolean = true, tag: String, surChoix: (String) -> Unit) {
    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        codes.forEach { code ->
            val m = Modifier.weight(1f).heightIn(min = 48.dp).testTag("$tag-$code")
            if (code == choisi) Button(onClick = { surChoix(code) }, enabled = actif, modifier = m) { Text(libelle(code)) }
            else OutlinedButton(onClick = { surChoix(code) }, enabled = actif, modifier = m) { Text(libelle(code)) }
        }
    }
}

/**
 * Premier degré (socle 50, E50-8), miroir de l'écran web : on choisit sa classe, puis l'appel de la demi-journée, le cahier
 * journal, le livret ou l'équipe. Profil d'école, ONDE, liste communale et affectation de l'équipe restent sur le web.
 */
@Composable
fun EcranEcole(modele: AppModele, moi: String?, peutRouvrir: Boolean) {
    val client = modele.client!!
    val aujourdHui = remember { LocalDate.now().toString() }
    var classeId by rememberSaveable { mutableStateOf<String?>(null) }
    var section by rememberSaveable { mutableStateOf("appel") }

    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("École")
        Chargeur("ecole-classes", modele::sessionPerdue, { direct(client.mesClassesEcole(aujourdHui)) }) { toutes, _ ->
            val classes = Ecole.classesAffichees(toutes)
            if (classes.isEmpty()) {
                Text("Aucune classe : l'appel, le cahier journal et le livret s'ouvrent sur vos classes.")
            } else {
                val classe = classes.firstOrNull { it.id == classeId } ?: classes.first()
                if (classes.size > 1) {
                    Choix("Classe", classe.id, classes.map { it.id }, { id -> classes.firstOrNull { it.id == id }?.let(Ecole::titreClasse) ?: "—" }, tag = "ecole-classe") { classeId = it }
                } else {
                    Text(Ecole.titreClasse(classe), style = MaterialTheme.typography.titleMedium)
                }
                listOf(
                    listOf("tableau" to "Tableau", "appel" to "Appel", "cahier" to "Cahier", "livret" to "Livret"),
                    listOf("equipe" to "Équipe", "mot" to "Mot", "photos" to "Photos"),
                ).forEach { rangee ->
                    Row(Modifier.fillMaxWidth().selectableGroup(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                        rangee.forEach { (code, titre) ->
                            val m = Modifier.weight(1f).heightIn(min = 48.dp).testTag("ecole-section-$code")
                            if (code == section) Button(onClick = { section = code }, modifier = m, contentPadding = androidx.compose.foundation.layout.PaddingValues(4.dp)) { Text(titre) }
                            else OutlinedButton(onClick = { section = code }, modifier = m, contentPadding = androidx.compose.foundation.layout.PaddingValues(4.dp)) { Text(titre) }
                        }
                    }
                }
                HorizontalDivider()
                when (section) {
                    "tableau" -> SectionTableau(modele, aujourdHui)
                    "appel" -> SectionAppel(modele, classe, aujourdHui, peutRouvrir)
                    "cahier" -> SectionCahier(modele, classe, aujourdHui)
                    "livret" -> SectionLivret(modele, classe, aujourdHui)
                    "mot" -> SectionMotFamilles(modele, classe, aujourdHui)
                    "photos" -> SectionPhotos(modele, classe)
                    else -> SectionEquipe(modele, classe, aujourdHui, moi)
                }
            }
        }
    }
}

// ---------- Tableau de l'école ----------

@Composable
private fun SectionTableau(modele: AppModele, jour: String) {
    val client = modele.client!!
    Chargeur("ecole-tableau:$jour", modele::sessionPerdue, { direct(client.tableauEcoles(jour)) }) { tableau, _ ->
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (tableau.ecoles.isEmpty()) Text("Aucune école n'est déclarée.")
            tableau.ecoles.forEach { e ->
                Text(e.nom, style = MaterialTheme.typography.titleMedium)
                Text(e.sansClasse ?: Ecole.resumeRetards(e.classes), Modifier.testTag("ecole-retards"))
                e.classes.forEach { c ->
                    Ligne(
                        "${c.libelle} (${c.effectif})",
                        "Matin : ${Ecole.libelleEtatAppel(c.matin)} · Après-midi : ${Ecole.libelleEtatAppel(c.apresMidi)}",
                        modifier = Modifier.testTag("ecole-classe-ligne"),
                    )
                }
                if (e.alertes.isNotEmpty()) Text("Au seuil de ${e.seuil} demi-journées", style = MaterialTheme.typography.titleSmall)
                e.alertes.forEach { a ->
                    Ligne("${a.prenom} ${a.nom} (${a.classe})", "${a.demiJournees} demi-journées sans motif légitime", modifier = Modifier.testTag("ecole-alerte"))
                }
                HorizontalDivider()
            }
        }
    }
}

// ---------- Appel ----------

@Composable
private fun SectionAppel(modele: AppModele, classe: ClasseEcole, jour: String, peutRouvrir: Boolean) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var demi by rememberSaveable { mutableStateOf(Ecole.demiJourneeParDefaut(LocalTime.now().hour)) }
    var appel by remember(classe.id, demi) { mutableStateOf<AppelEcole?>(null) }
    var detail by remember(classe.id) { mutableStateOf<ClasseDetailEcole?>(null) }
    var saisies by remember(classe.id, demi) { mutableStateOf<Map<String, SaisieAppel>>(emptyMap()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var message by remember(classe.id) { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmerCloture by remember { mutableStateOf(false) }
    var reouvrir by remember { mutableStateOf(false) }
    var essai by remember { mutableIntStateOf(0) }

    LaunchedEffect(classe.id, demi, essai) {
        appel = null
        val a = garde(modele, { erreur = it }) {
            val ouvert = modele.cles.executer("ecole-ouvrir:${classe.id}:$jour:$demi") { k -> client.ouvrirAppelEcole(classe.id, jour, demi, k) }
            if (detail == null) detail = client.classeEcole(classe.id, jour)
            ouvert
        }
        if (a != null) {
            appel = a
            saisies = Ecole.saisiesDepuis(a)
        }
    }

    val a = appel
    val eleves = detail?.eleves.orEmpty()
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Bascule(Ecole.DEMI_JOURNEES, demi, Ecole::libelleDemiJournee, actif = !envoi, tag = "ecole-demi") { demi = it; message = null }
        MessageErreur(erreur)
        if (a == null) {
            if (erreur != null) Button(onClick = { essai++ }) { Text("Réessayer") } else Text("Ouverture de l'appel…")
            return@Column
        }
        val attendus = a.attendus
        Text(Ecole.resume(attendus, saisies), style = MaterialTheme.typography.titleMedium, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("ecole-resume"))
        message?.let { Text(it, modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite }) }

        if (a.cloture) {
            Text("Appel clôturé.", style = MaterialTheme.typography.titleSmall)
        } else {
            OutlinedButton(
                onClick = { saisies = Ecole.toutPresent(attendus, saisies); message = null },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-tous-presents"),
            ) { Text("Tous présents") }
        }

        Ecole.elevesTries(eleves, attendus).forEach { e ->
            val s = saisies[e.id] ?: SaisieAppel()
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                        Text("${e.prenom} ${e.nom}", Modifier.weight(1f), style = MaterialTheme.typography.bodyLarge)
                        Text(Ecole.libelleStatut(s.statut), style = MaterialTheme.typography.labelLarge)
                    }
                    Bascule(listOf("present", "absent", "retard"), s.statut, Ecole::libelleStatut, actif = !envoi && !a.cloture, tag = "ecole-statut-${e.id}") {
                        saisies = saisies + (e.id to s.copy(statut = it)); message = null
                    }
                    if (s.statut == "absent") {
                        Choix("Motif", s.motif, Ecole.MOTIFS, { Ecole.libelleMotif(it ?: "inconnu") }, actif = !envoi && !a.cloture, tag = "ecole-motif-${e.id}") {
                            saisies = saisies + (e.id to s.copy(motif = it))
                        }
                    }
                    if (s.statut == "retard") {
                        val err = Ecole.erreurHeure(s)
                        OutlinedTextField(
                            s.heure, { saisies = saisies + (e.id to s.copy(heure = it.take(6))) },
                            label = { Text("Heure d'arrivée") },
                            supportingText = { Text(err ?: "Exemple : 08:40") },
                            isError = err != null && s.heure.isNotBlank(),
                            enabled = !envoi && !a.cloture,
                            singleLine = true,
                            modifier = Modifier.fillMaxWidth().testTag("ecole-heure-${e.id}"),
                        )
                    }
                }
            }
        }

        fun enregistrer(succes: String, apres: suspend (AppelEcole) -> AppelEcole?) {
            val refus = Ecole.erreurSaisie(saisies, eleves)
            if (refus != null) { erreur = refus; return }
            envoi = true
            portee.launch {
                val lignes = Ecole.lignesAEnvoyer(saisies)
                val r = garde(modele, { erreur = it }) {
                    val enregistre = modele.cles.executer("ecole-saisir:${a.id}:${lignes.hashCode()}") { k -> client.saisirAppelEcole(a.id, lignes, k) }
                    apres(enregistre) ?: enregistre
                }
                if (r != null) {
                    appel = r
                    saisies = Ecole.saisiesDepuis(r)
                    message = succes
                }
                envoi = false
                confirmerCloture = false
            }
        }

        if (!a.cloture) {
            Button(
                onClick = { enregistrer("Appel enregistré.") { it } },
                enabled = !envoi && saisies.isNotEmpty(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-enregistrer"),
            ) { Text("Enregistrer") }
            Button(
                onClick = {
                    val reste = Ecole.sansStatut(attendus, saisies)
                    if (reste.isNotEmpty()) erreur = "Il reste ${reste.size} élève(s) à pointer avant de clôturer."
                    else if (Ecole.erreurSaisie(saisies, eleves) != null) erreur = Ecole.erreurSaisie(saisies, eleves)
                    else { erreur = null; confirmerCloture = true }
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-cloturer"),
            ) { Text("Appel fait") }
        } else if (!peutRouvrir) {
            Text("Une correction se demande à la direction de l'école.")
        } else {
            OutlinedButton(
                onClick = { reouvrir = true },
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("ecole-rouvrir"),
            ) { Text("Rouvrir pour corriger") }
        }

        if (confirmerCloture) {
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) confirmerCloture = false },
                title = { Text("Clôturer l'appel ?") },
                text = { Text(Ecole.confirmationCloture(attendus, saisies, demi)) },
                confirmButton = {
                    TextButton(
                        enabled = !envoi,
                        modifier = Modifier.testTag("ecole-cloturer-confirmer"),
                        onClick = {
                            enregistrer("Appel clôturé.") { enregistre ->
                                modele.cles.executer("ecole-cloturer:${enregistre.id}") { k -> client.cloturerAppelEcole(enregistre.id, k) }
                            }
                        },
                    ) { Text("Clôturer") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { confirmerCloture = false }) { Text("Annuler") } },
            )
        }

        if (reouvrir) {
            var motif by remember { mutableStateOf("") }
            AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!envoi) reouvrir = false },
                title = { Text("Rouvrir l'appel") },
                text = {
                    Column(Modifier.selectableGroup().verticalScroll(rememberScrollState())) {
                        Text("Motif de la correction (obligatoire, tracé) :")
                        Ecole.MOTIFS_REOUVERTURE.forEach { v ->
                            Row(
                                Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = v == motif, role = Role.RadioButton, onClick = { motif = v }),
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                RadioButton(selected = v == motif, onClick = null)
                                Text(Ecole.libelleMotifReouverture(v), Modifier.padding(start = 8.dp))
                            }
                        }
                    }
                },
                confirmButton = {
                    TextButton(
                        enabled = !envoi && Ecole.motifReouvertureValide(motif),
                        modifier = Modifier.testTag("ecole-rouvrir-confirmer"),
                        onClick = {
                            envoi = true
                            portee.launch {
                                val r = garde(modele, { erreur = it }) {
                                    modele.cles.executer("ecole-rouvrir:${a.id}:$motif") { k -> client.rouvrirAppelEcole(a.id, motif, k) }
                                }
                                if (r != null) { appel = r; saisies = Ecole.saisiesDepuis(r); message = "Appel rouvert." }
                                envoi = false
                                reouvrir = false
                            }
                        },
                    ) { Text("Rouvrir") }
                },
                dismissButton = { TextButton(enabled = !envoi, onClick = { reouvrir = false }) { Text("Annuler") } },
            )
        }
    }
}

// ---------- Cahier journal ----------

@Composable
private fun SectionCahier(modele: AppModele, classe: ClasseEcole, aujourdHui: String) {
    val client = modele.client!!
    var jour by rememberSaveable { mutableStateOf(aujourdHui) }
    var version by remember { mutableIntStateOf(0) }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            TextButton(onClick = { jour = LocalDate.parse(jour).minusDays(1).toString() }, modifier = Modifier.heightIn(min = 48.dp).testTag("cahier-veille")) { Text("◀ Veille") }
            Text(dateFr(jour), Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
            TextButton(onClick = { jour = LocalDate.parse(jour).plusDays(1).toString() }, modifier = Modifier.heightIn(min = 48.dp).testTag("cahier-lendemain")) { Text("Lendemain ▶") }
        }
        Chargeur("cahier:${classe.id}:$jour:$version", modele::sessionPerdue, { direct(client.cahierJournal(classe.id, jour)) }) { page, _ ->
            CahierPage(modele, classe, jour, page) { version++ }
        }
    }
}

@Composable
private fun CahierPage(modele: AppModele, classe: ClasseEcole, jour: String, page: PageCahierJournal?, recharger: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var entrees by remember(page) { mutableStateOf(Ecole.editionDepuis(page)) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmerVisa by remember { mutableStateOf(false) }
    val fige = page?.visee == true

    Text(Ecole.resumeCahier(page), Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    entrees.forEachIndexed { i, e ->
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Bascule(Ecole.DEMI_JOURNEES, e.demiJournee, Ecole::libelleDemiJournee, actif = !fige && !envoi, tag = "cahier-demi-$i") {
                    entrees = entrees.toMutableList().also { l -> l[i] = e.copy(demiJournee = it) }
                }
                Choix("Domaine", e.domaine, Ecole.DOMAINES_CAHIER, { Ecole.libelleDomaine(it ?: "autre") }, actif = !fige && !envoi, tag = "cahier-domaine-$i") {
                    entrees = entrees.toMutableList().also { l -> l[i] = e.copy(domaine = it) }
                }
                OutlinedTextField(
                    e.contenu, { t -> entrees = entrees.toMutableList().also { l -> l[i] = e.copy(contenu = t.take(Ecole.CAHIER_CONTENU_MAX + 50)) } },
                    label = { Text("Ce qui a été fait") },
                    enabled = !fige && !envoi,
                    minLines = 2,
                    modifier = Modifier.fillMaxWidth().testTag("cahier-contenu-$i"),
                )
                if (!fige) TextButton(onClick = { entrees = entrees.filterIndexed { j, _ -> j != i } }, enabled = !envoi, modifier = Modifier.heightIn(min = 48.dp)) { Text("Supprimer cette entrée") }
            }
        }
    }
    MessageErreur(erreur)
    if (!fige) {
        OutlinedButton(
            onClick = { entrees = entrees + EntreeEdition() },
            enabled = !envoi && entrees.size < Ecole.CAHIER_ENTREES_MAX,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cahier-ajouter"),
        ) { Text("Ajouter une entrée") }
        TextButton(
            onClick = {
                envoi = true
                erreur = null
                portee.launch {
                    val precedente = garde(modele, { erreur = it }) { client.cahierJournal(classe.id, LocalDate.parse(jour).minusWeeks(1).toString()) }
                    envoi = false
                    val reprises = Ecole.editionDepuis(precedente)
                    if (reprises.isEmpty()) {
                        if (erreur == null) erreur = "Aucune page à reprendre le même jour de la semaine précédente."
                    } else {
                        entrees = (entrees + reprises).take(Ecole.CAHIER_ENTREES_MAX)
                    }
                }
            },
            enabled = !envoi && entrees.size < Ecole.CAHIER_ENTREES_MAX,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cahier-reprendre"),
        ) { Text("Reprendre la semaine précédente") }
        Button(
            onClick = {
                val refus = Ecole.erreurCahier(entrees)
                if (refus != null) { erreur = refus; return@Button }
                envoi = true
                portee.launch {
                    val corps = Ecole.entreesAEnvoyer(entrees)
                    val r = garde(modele, { erreur = it }) {
                        modele.cles.executer("cahier-ecrire:${classe.id}:$jour:${corps.hashCode()}") { k -> client.ecrireCahierJournal(classe.id, jour, corps, k) }
                    }
                    envoi = false
                    if (r != null) recharger()
                }
            },
            enabled = !envoi && (entrees.isNotEmpty() || page != null),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cahier-enregistrer"),
        ) { Text("Enregistrer la page") }
    }
    if (page != null) {
        if (!fige) {
            OutlinedButton(
                onClick = { confirmerVisa = true },
                enabled = !envoi && entrees.isNotEmpty(),
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cahier-viser"),
            ) { Text("Viser la page (direction)") }
        } else {
            OutlinedButton(
                onClick = {
                    envoi = true
                    portee.launch {
                        val r = garde(modele, { erreur = it }) { modele.cles.executer("cahier-rouvrir:${page.id}") { k -> client.rouvrirCahierJournal(page.id, k) } }
                        envoi = false
                        if (r != null) recharger()
                    }
                },
                enabled = !envoi,
                modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("cahier-rouvrir"),
            ) { Text("Rouvrir la page (direction)") }
        }
    }
    if (confirmerVisa && page != null) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmerVisa = false },
            title = { Text("Viser cette page ?") },
            text = { Text("Une page visée ne peut plus être modifiée sans être rouverte. Pensez à enregistrer d'abord vos changements.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        envoi = true
                        portee.launch {
                            val r = garde(modele, { erreur = it }) { modele.cles.executer("cahier-viser:${page.id}") { k -> client.viserCahierJournal(page.id, k) } }
                            envoi = false
                            confirmerVisa = false
                            if (r != null) recharger()
                        }
                    },
                ) { Text("Viser") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmerVisa = false }) { Text("Annuler") } },
        )
    }
}

// ---------- Livret ----------

@Composable
private fun SectionLivret(modele: AppModele, classe: ClasseEcole, jour: String) {
    val client = modele.client!!
    var eleveId by rememberSaveable { mutableStateOf<String?>(null) }
    var periode by rememberSaveable { mutableStateOf("T1") }
    var version by remember { mutableIntStateOf(0) }
    Chargeur("livret-eleves:${classe.id}", modele::sessionPerdue, { direct(client.classeEcole(classe.id, jour)) }) { detail, _ ->
        val eleves = Ecole.elevesTries(detail.eleves)
        if (eleves.isEmpty()) {
            Text("Aucun élève dans cette classe.")
        } else {
            val eleve = eleves.firstOrNull { it.id == eleveId } ?: eleves.first()
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Choix("Élève", eleve.id, eleves.map { it.id }, { id -> eleves.firstOrNull { it.id == id }?.let { "${it.prenom} ${it.nom}" } ?: "—" }, tag = "livret-eleve") { eleveId = it }
                Choix("Période", periode, Ecole.PERIODES, { Ecole.libellePeriode(it ?: "") }, tag = "livret-periode") { periode = it }
                Chargeur("livret:${detail.classe.anneeId}:${eleve.id}:$periode:$version", modele::sessionPerdue, {
                    direct(client.livretEcole(detail.classe.anneeId, eleve.id, periode))
                }) { livret, _ ->
                    LivretFiche(modele, detail.classe.anneeId, livret) { version++ }
                }
            }
        }
    }
}

@Composable
private fun LivretFiche(modele: AppModele, annee: String, livret: LivretPeriode, recharger: () -> Unit) {
    val client = modele.client!!
    val portee = rememberCoroutineScope()
    var choix by remember(livret) { mutableStateOf(Ecole.choixDepuis(livret)) }
    var appreciation by remember(livret) { mutableStateOf(livret.appreciation ?: "") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    var confirmerVisa by remember { mutableStateOf(false) }
    val fige = livret.vise
    val erreurAppreciation = Ecole.erreurAppreciation(appreciation)

    Text(Ecole.resumeLivret(livret, choix), Modifier.semantics { liveRegion = LiveRegionMode.Polite })
    livret.domainesAttendus.forEach { d ->
        Choix(
            Ecole.libelleDomaineLivret(d), choix[d], Ecole.MAITRISES, { Ecole.libelleMaitrise(it) },
            actif = !fige && !envoi, tag = "livret-domaine-$d",
        ) { choix = choix + (d to it) }
    }
    OutlinedTextField(
        appreciation, { appreciation = it.take(Ecole.APPRECIATION_MAX + 50) },
        label = { Text("Appréciation") },
        supportingText = { Text(erreurAppreciation ?: "${appreciation.trim().length}/${Ecole.APPRECIATION_MAX}") },
        isError = erreurAppreciation != null,
        enabled = !fige && !envoi,
        minLines = 3,
        modifier = Modifier.fillMaxWidth().testTag("livret-appreciation"),
    )
    MessageErreur(erreur)

    fun enregistrer() {
        if (erreurAppreciation != null) { erreur = erreurAppreciation; return }
        envoi = true
        portee.launch {
            val positions = Ecole.positionsAEnvoyer(livret.domainesAttendus, Ecole.choixModifies(livret, choix))
            val ok = garde(modele, { erreur = it }) {
                if (positions.isNotEmpty()) {
                    modele.cles.executer("livret-positions:${livret.eleveId}:${livret.periode}:${positions.hashCode()}") { k ->
                        client.positionnerLivretEcole(annee, livret.eleveId, livret.periode, positions, k)
                    }
                }
                if (appreciation.isNotBlank() && Ecole.appreciationModifiee(livret, appreciation)) {
                    modele.cles.executer("livret-appreciation:${livret.eleveId}:${livret.periode}:${appreciation.hashCode()}") { k ->
                        client.apprecierLivretEcole(annee, livret.eleveId, livret.periode, appreciation.trim(), k)
                    }
                }
                true
            }
            envoi = false
            if (ok == true) recharger()
        }
    }

    if (!fige) {
        Button(
            onClick = { enregistrer() },
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("livret-enregistrer"),
        ) { Text("Enregistrer") }
        OutlinedButton(
            onClick = { confirmerVisa = true },
            enabled = !envoi && Ecole.visaPossible(livret, choix, appreciation),
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("livret-viser"),
        ) { Text("Viser le livret (direction)") }
        if (Ecole.aDesChangements(livret, choix, appreciation)) Text("Enregistrez vos changements avant de viser.")
    }
    if (confirmerVisa) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) confirmerVisa = false },
            title = { Text("Viser ce livret ?") },
            text = { Text("Le livret enregistré est visé : il ne peut plus être modifié sans être rouvert sur le web.") },
            confirmButton = {
                TextButton(
                    enabled = !envoi,
                    onClick = {
                        envoi = true
                        portee.launch {
                            val r = garde(modele, { erreur = it }) {
                                modele.cles.executer("livret-viser:${livret.eleveId}:${livret.periode}") { k -> client.viserLivretEcole(annee, livret.eleveId, livret.periode, k) }
                            }
                            envoi = false
                            confirmerVisa = false
                            if (r != null) recharger()
                        }
                    },
                ) { Text("Viser") }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { confirmerVisa = false }) { Text("Annuler") } },
        )
    }
}

// ---------- Équipe ----------

@Composable
private fun SectionEquipe(modele: AppModele, classe: ClasseEcole, jour: String, moi: String?) {
    val client = modele.client!!
    Chargeur("equipe:${classe.id}", modele::sessionPerdue, { direct(client.equipeClasseEcole(classe.id)) }) { equipe, _ ->
        Column {
            Text("Équipe de ${Ecole.titreClasse(classe)}", style = MaterialTheme.typography.titleMedium)
            if (equipe.isEmpty()) Text("Aucune affectation enregistrée pour cette classe.")
            Ecole.equipeTriee(equipe).forEach { m ->
                Ligne(
                    Ecole.libelleMembre(m, moi),
                    Ecole.periodeEquipe(m, ::dateFr),
                    if (Ecole.enPoste(m, jour)) "En poste" else "Hors période",
                )
                HorizontalDivider()
            }
            Text("Les affectations (titulaire, remplaçant, décloisonnement, décharge, ATSEM) se gèrent sur le web.", style = MaterialTheme.typography.bodySmall)
        }
    }
}
