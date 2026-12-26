package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.core.AppreciationEnregistree
import fr.scolia.mobile.core.Appreciations
import fr.scolia.mobile.core.EnseignementEva
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.LigneSerieAppreciation
import fr.scolia.mobile.core.PeriodeEva
import fr.scolia.mobile.core.SerieAppreciations
import fr.scolia.mobile.core.SuiviEvaluations
import fr.scolia.mobile.core.saisirAppreciation
import fr.scolia.mobile.core.serieAppreciations
import kotlinx.coroutines.launch
import java.time.LocalDate
import java.time.ZoneId

/** Déclaration de l'écran « Appréciations de bulletin » (une ligne dans [RegistreEcrans]). */
val ecranAppreciations = EcranDeclare(Appreciations.MODULE) { m, _, _ -> EcranAppreciations(m) }

// Professeur : cours → période → chaque élève avec sa moyenne du cours à côté ; écrire l'appréciation (brouillon ou validée). Le serveur
// juge le droit sur le cours, la fenêtre de la période, la longueur et les versions ; ses avertissements de cohérence sont affichés tels
// quels. Appréciation générale, banque de phrases, aide à la rédaction et historique : web. Rien en cache hors ligne.

private fun <T> directAppreciations(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

private suspend fun <T> ouvertSinonAppreciations(vide: T, lire: suspend () -> T): T =
    try { lire() } catch (e: ErreurApi.Interdit) { vide } catch (e: ErreurApi.Introuvable) { vide }

@Composable
fun EcranAppreciations(modele: AppModele) {
    var cours by remember { mutableStateOf<EnseignementEva?>(null) }
    var periode by remember { mutableStateOf<PeriodeEva?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var avertissements by remember { mutableStateOf<List<String>>(emptyList()) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Appréciations de bulletin")
        message?.let { Text(it, style = MaterialTheme.typography.titleMedium, modifier = Modifier.testTag("appreciation-message")) }
        avertissements.forEach { Text("À vérifier : $it", color = MaterialTheme.colorScheme.error) }
        Chargeur("appreciations-cours", modele::sessionPerdue, {
            directAppreciations(ouvertSinonAppreciations(emptyList<EnseignementEva>()) { modele.client!!.evaEnseignements() })
        }) { l, _ ->
            Text("Mes cours", style = MaterialTheme.typography.titleMedium)
            if (l.isEmpty()) Text("Aucun cours à afficher.")
            l.forEach { e ->
                FilterChip(
                    selected = cours?.coursId == e.coursId,
                    onClick = { cours = e; periode = null; message = null; avertissements = emptyList() },
                    label = { Text(e.libelle) },
                    modifier = Modifier.heightIn(min = 48.dp).testTag("appreciation-cours-${e.coursId}"),
                )
            }
        }
        val c = cours
        if (c != null) {
            Chargeur("appreciations-periodes-${c.coursId}", modele::sessionPerdue, {
                directAppreciations(ouvertSinonAppreciations(emptyList<PeriodeEva>()) { modele.client!!.evaPeriodes(c.coursId) })
            }) { periodes, _ ->
                val jour = LocalDate.now(ZoneId.of("Europe/Paris")).toString()
                val choisie = periode ?: SuiviEvaluations.periodeParDefaut(periodes, jour)
                Text("Période", style = MaterialTheme.typography.titleMedium)
                periodes.forEach { p ->
                    FilterChip(
                        selected = choisie?.id == p.id,
                        onClick = { periode = p; message = null; avertissements = emptyList() },
                        label = { Text(p.libelle) },
                        modifier = Modifier.heightIn(min = 48.dp).testTag("appreciation-periode-${p.id}"),
                    )
                }
                if (choisie != null) SerieVue(modele, c, choisie, { message = it }, { avertissements = it })
            }
        }
        Text(Appreciations.RESTE_WEB, style = MaterialTheme.typography.bodySmall)
    }
}

@Composable
private fun SerieVue(
    modele: AppModele,
    c: EnseignementEva,
    p: PeriodeEva,
    surMessage: (String) -> Unit,
    surAvertissements: (List<String>) -> Unit,
) {
    Chargeur("appreciations-${c.coursId}-${p.id}", modele::sessionPerdue, {
        directAppreciations(modele.client!!.serieAppreciations(c.coursId, p.id))
    }) { s, recharger ->
        Titre(s.libelle)
        Text(Appreciations.resume(s), modifier = Modifier.testTag("appreciation-resume"))
        s.eleves.forEach { l -> CarteAppreciation(modele, s, l, surMessage, surAvertissements, recharger) }
    }
}

@Composable
private fun CarteAppreciation(
    modele: AppModele,
    s: SerieAppreciations,
    l: LigneSerieAppreciation,
    surMessage: (String) -> Unit,
    surAvertissements: (List<String>) -> Unit,
    recharger: () -> Unit,
) {
    val portee = rememberCoroutineScope()
    var edition by remember(l.eleveId) { mutableStateOf(false) }
    var texte by remember(l.eleveId) { mutableStateOf("") }
    var envoi by remember(l.eleveId) { mutableStateOf(false) }
    var erreur by remember(l.eleveId) { mutableStateOf<String?>(null) }
    val limite = Appreciations.limite(s, l)

    fun enregistrer(valider: Boolean) {
        val faute = Appreciations.erreur(texte, limite)
        if (faute != null) { erreur = faute; return }
        val corps = Appreciations.corps(s, l, texte, valider)
        envoi = true
        portee.launch {
            erreur = null
            try {
                val r: AppreciationEnregistree = modele.cles.executer(Appreciations.intention(corps), Appreciations.FAMILLE_INTENTION) { k ->
                    modele.client!!.saisirAppreciation(corps, k)
                }
                surMessage("${Appreciations.nomComplet(l)} : ${Appreciations.libelleEnregistree(r)}")
                surAvertissements(r.controles.map { it.message })
                edition = false
                recharger()
            } catch (e: ErreurApi.NonAuthentifie) {
                modele.sessionPerdue()
            } catch (e: ErreurApi.AppliTropAncienne) {
                MiseAJour.exiger(e.message)
            } catch (e: ErreurApi.Interdit) {
                erreur = Appreciations.REFUS
            } catch (e: ErreurApi.Refus) {
                erreur = if (e.statut == 409 && e.reessayerApresS == null) Appreciations.CONFLIT else (e.message ?: "L'envoi n'a pas abouti.")
            } catch (e: kotlinx.coroutines.CancellationException) {
                throw e
            } catch (e: Exception) {
                erreur = e.message ?: "L'envoi n'a pas abouti."
            } finally {
                envoi = false
            }
        }
    }

    Card(Modifier.fillMaxWidth().testTag("appreciation-${l.eleveId}")) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                Text(Appreciations.nomComplet(l), style = MaterialTheme.typography.titleSmall)
                Text("Moy. ${Appreciations.moyenne(l)}", style = MaterialTheme.typography.bodyMedium)
            }
            Text(Appreciations.libelleEtat(l), style = MaterialTheme.typography.bodySmall)
            val t = Appreciations.texteInitial(l)
            if (t.isNotBlank()) Text(t)
            l.controles.forEach { Text("À vérifier : ${it.message}", color = MaterialTheme.colorScheme.error, style = MaterialTheme.typography.bodySmall) }
            if (Appreciations.peutEcrire(s, l)) {
                OutlinedButton(
                    onClick = { texte = t; erreur = null; edition = true },
                    modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("appreciation-ecrire-${l.eleveId}"),
                ) { Text(if (t.isBlank()) "Écrire l'appréciation" else "Modifier l'appréciation") }
            }
        }
    }
    if (edition) {
        AlertDialog(
            properties = DIALOGUE_SECURISE,
            onDismissRequest = { if (!envoi) edition = false },
            title = { Text(Appreciations.nomComplet(l)) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        texte, { texte = if (limite > 0) it.take(limite + 50) else it },
                        label = { Text("Appréciation") }, minLines = 4,
                        modifier = Modifier.fillMaxWidth().testTag("appreciation-texte"),
                    )
                    if (limite > 0) Text("${texte.trim().length} / $limite", style = MaterialTheme.typography.bodySmall)
                    MessageErreur(erreur)
                }
            },
            confirmButton = {
                Row {
                    TextButton(enabled = !envoi, modifier = Modifier.testTag("appreciation-brouillon"), onClick = { enregistrer(false) }) { Text("Brouillon") }
                    Button(enabled = !envoi, modifier = Modifier.testTag("appreciation-valider"), onClick = { enregistrer(true) }) { Text("Valider") }
                }
            },
            dismissButton = { TextButton(enabled = !envoi, onClick = { edition = false }) { Text("Annuler") } },
        )
    }
}
