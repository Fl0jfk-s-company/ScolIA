package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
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
import fr.scolia.mobile.core.EntreeFile
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.VieScolaireJour
import fr.scolia.mobile.core.exclusDuJour
import fr.scolia.mobile.core.fileDuMatin
import fr.scolia.mobile.core.prendreAlerte
import fr.scolia.mobile.core.prevenirMaintenant
import fr.scolia.mobile.core.traiterAlerte
import kotlinx.coroutines.launch

private enum class Onglet(val libelle: String) { FILE("À faire"), EXCLUS("Exclus de cours"), ABSENCES("Absences") }

/** Geste en attente de confirmation. */
private sealed class Geste {
    data class Cloturer(val e: EntreeFile, val code: String) : Geste()
    data class Prevenir(val e: EntreeFile, val raison: String) : Geste()
}

/**
 * Vie scolaire du jour (socle 12, AS6 et AS14b-bis) : la file du matin classée par le serveur, les exclus de cours
 * non arrivés, « je prends » / clôture d'une alerte, et « prévenir la famille maintenant » (après confirmation :
 * un avis part). Le détail des décisions et des courriers reste sur le web (D-003). Jamais de cache hors ligne.
 */
@Composable
fun EcranVieScolaireJour(modele: AppModele, monId: String) {
    var onglet by rememberSaveable { mutableStateOf(Onglet.FILE) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Vie scolaire")
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Onglet.entries.forEach { o ->
                FilterChip(
                    selected = o == onglet,
                    onClick = { onglet = o },
                    label = { Text(o.libelle) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("vs-onglet-${o.name}"),
                )
            }
        }
        when (onglet) {
            Onglet.FILE -> FileDuMatinVue(modele, monId)
            Onglet.EXCLUS -> ExclusVue(modele)
            Onglet.ABSENCES -> AbsencesATraiterVue(modele)
        }
    }
}

private fun <T> direct(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

@Composable
private fun FileDuMatinVue(modele: AppModele, monId: String) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var categorie by rememberSaveable { mutableStateOf<String?>(null) }
    var toutEtablissement by rememberSaveable { mutableStateOf(false) }
    var geste by remember { mutableStateOf<Geste?>(null) }
    var enCours by remember { mutableStateOf(false) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var info by remember { mutableStateOf<String?>(null) }
    val portee = rememberCoroutineScope()

    fun lancer(intention: String, bloc: suspend (String) -> String) {
        enCours = true
        portee.launch {
            erreur = null
            info = null
            try {
                info = modele.cles.executer(intention, bloc = bloc)
                version++
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: ErreurApi.HorsLigne) {
                erreur = VieScolaireJour.MESSAGE_COUPURE
            } catch (e: Exception) {
                erreur = e.message
            } finally {
                enCours = false
                geste = null
            }
        }
    }

    Chargeur(version, modele::sessionPerdue, { direct(client.fileDuMatin()) }) { complete, recharger ->
        val f = VieScolaireJour.perimetre(complete, toutEtablissement)
        if (complete.mesClasses.isNotEmpty()) {
            FilterChip(selected = toutEtablissement, onClick = { toutEtablissement = !toutEtablissement }, label = { Text("Tout l'établissement") }, modifier = Modifier.heightIn(min = 48.dp))
        }
        val compteurs = VieScolaireJour.compteurs(f)
        Text("Au ${dateFr(f.jour)} à ${fr.scolia.mobile.core.Inclusion.heure(f.heureLocale)}.", style = MaterialTheme.typography.bodySmall)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.horizontalScroll(rememberScrollState())) {
            FilterChip(selected = categorie == null, onClick = { categorie = null }, label = { Text("Tout (${f.entrees.size})") }, modifier = Modifier.heightIn(min = 48.dp))
            VieScolaireJour.CATEGORIES.filter { (compteurs[it] ?: 0) > 0 }.forEach { c ->
                FilterChip(
                    selected = categorie == c,
                    onClick = { categorie = c },
                    label = { Text("${VieScolaireJour.libelleCategorie(c)} (${compteurs[c]})") },
                    modifier = Modifier.heightIn(min = 48.dp),
                )
            }
        }
        MessageErreur(erreur)
        info?.let { Text(it, Modifier.semantics { liveRegion = LiveRegionMode.Polite }.testTag("vs-info")) }
        val lignes = VieScolaireJour.file(f, categorie)
        if (lignes.isEmpty()) Text("Rien à traiter pour le moment.")
        lignes.forEach { e ->
            Card(Modifier.fillMaxWidth().testTag("vs-ligne-${e.cle}")) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Ligne(VieScolaireJour.nomEleve(e), VieScolaireJour.detail(e), VieScolaireJour.libelleCategorie(e.categorie))
                    if (VieScolaireJour.prisParUnAutre(e, monId)) Text("Pris en charge par un collègue.")
                    if (VieScolaireJour.prisParMoi(e, monId)) Text("Vous l'avez pris en charge.")
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (VieScolaireJour.peutPrendre(e, monId)) {
                            OutlinedButton(
                                enabled = !enCours,
                                modifier = Modifier.heightIn(min = 48.dp).testTag("vs-prendre-${e.cle}"),
                                onClick = { lancer(VieScolaireJour.intentionPrendre(e.alerteId!!)) { k -> client.prendreAlerte(e.alerteId!!, k); "Alerte prise en charge pour quinze minutes." } },
                            ) { Text("Je prends") }
                        }
                    }
                    if (VieScolaireJour.peutCloturer(e, monId)) {
                        Text("Clôturer l'alerte :", style = MaterialTheme.typography.labelLarge)
                        VieScolaireJour.CLOTURES.forEach { code ->
                            TextButton(
                                enabled = !enCours,
                                modifier = Modifier.heightIn(min = 48.dp),
                                onClick = { geste = Geste.Cloturer(e, code) },
                            ) { Text(VieScolaireJour.libelleCloture(code)) }
                        }
                    }
                    if (VieScolaireJour.peutPrevenir(e)) {
                        Text("Prévenir la famille maintenant :", style = MaterialTheme.typography.labelLarge)
                        VieScolaireJour.RAISONS_PREVENIR.forEach { r ->
                            TextButton(
                                enabled = !enCours,
                                modifier = Modifier.heightIn(min = 48.dp).testTag("vs-prevenir-${e.cle}-$r"),
                                onClick = { geste = Geste.Prevenir(e, r) },
                            ) { Text(VieScolaireJour.libelleRaisonPrevenir(r)) }
                        }
                    }
                }
            }
        }
        OutlinedButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }

        when (val g = geste) {
            null -> Unit
            is Geste.Cloturer -> AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!enCours) geste = null },
                title = { Text("Clôturer l'alerte ?") },
                text = { Text("${VieScolaireJour.nomEleve(g.e)} : « ${VieScolaireJour.libelleCloture(g.code)} ». La ligne quitte la file.") },
                confirmButton = {
                    TextButton(
                        enabled = !enCours,
                        modifier = Modifier.testTag("vs-confirmer"),
                        onClick = { lancer(VieScolaireJour.intentionCloturer(g.e.alerteId!!, g.code)) { k -> client.traiterAlerte(g.e.alerteId!!, g.code, k); "Alerte clôturée." } },
                    ) { Text("Clôturer") }
                },
                dismissButton = { TextButton(enabled = !enCours, onClick = { geste = null }) { Text("Annuler") } },
            )
            is Geste.Prevenir -> AlertDialog(
                properties = DIALOGUE_SECURISE,
                onDismissRequest = { if (!enCours) geste = null },
                title = { Text("Prévenir la famille maintenant ?") },
                text = { Text("Un avis part tout de suite aux responsables de ${VieScolaireJour.nomEleve(g.e)} (raison : ${VieScolaireJour.libelleRaisonPrevenir(g.raison)}). Il ne part qu'une fois par jour et par élève.") },
                confirmButton = {
                    TextButton(
                        enabled = !enCours,
                        modifier = Modifier.testTag("vs-confirmer"),
                        onClick = { lancer(VieScolaireJour.intentionPrevenir(g.e.eleveId!!, g.raison)) { k -> VieScolaireJour.messagePrevenir(client.prevenirMaintenant(g.e.eleveId!!, g.raison, k)) } },
                    ) { Text("Envoyer l'avis") }
                },
                dismissButton = { TextButton(enabled = !enCours, onClick = { geste = null }) { Text("Annuler") } },
            )
        }
    }
}

@Composable
private fun ExclusVue(modele: AppModele) {
    val client = modele.client!!
    Chargeur("exclus", modele::sessionPerdue, { direct(client.exclusDuJour()) }) { x, recharger ->
        Text("Élèves exclus de cours dont l'arrivée à la vie scolaire n'est pas confirmée.", style = MaterialTheme.typography.bodySmall)
        if (x.exclus.isEmpty()) Text("Aucun élève exclu en attente.")
        x.exclus.forEach { e ->
            Ligne(VieScolaireJour.libelleExclu(e), VieScolaireJour.detailExclu(e), if (e.urgent) "Urgent" else null)
            HorizontalDivider()
        }
        OutlinedButton(onClick = recharger, modifier = Modifier.heightIn(min = 48.dp)) { Text("Actualiser") }
    }
}

@Composable
private fun AbsencesATraiterVue(modele: AppModele) {
    Chargeur("vs", modele::sessionPerdue, { direct(modele.client!!.absencesATraiter()) }) { liste, _ ->
        Text("Le traitement détaillé (décisions, courriers) se fait sur le web.", style = MaterialTheme.typography.bodySmall)
        if (liste.isEmpty()) Text("Rien à traiter.")
        liste.forEach { a ->
            Ligne(a.eleveLabel ?: "Élève", "Du ${dateFr(a.debut)} au ${dateFr(a.fin)} · ${a.motif}", a.statut)
            HorizontalDivider()
        }
    }
}
