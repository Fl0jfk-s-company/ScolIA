package fr.scolia.mobile.app.ecrans

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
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
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import fr.scolia.mobile.app.AppModele
import fr.scolia.mobile.app.ui.Chargeur
import fr.scolia.mobile.app.ui.DIALOGUE_SECURISE
import fr.scolia.mobile.app.ui.Ligne
import fr.scolia.mobile.app.ui.MessageErreur
import fr.scolia.mobile.app.ui.MiseAJour
import fr.scolia.mobile.app.ui.Titre
import fr.scolia.mobile.app.ui.dateFr
import fr.scolia.mobile.core.CompetencesPersonnel
import fr.scolia.mobile.core.MODULE_POSITIONNER_COMPETENCES
import fr.scolia.mobile.core.EchelleCompetence
import fr.scolia.mobile.core.ElementCompetence
import fr.scolia.mobile.core.EleveCours
import fr.scolia.mobile.core.EleveLigne
import fr.scolia.mobile.core.EleveListe
import fr.scolia.mobile.core.ErreurApi
import fr.scolia.mobile.core.FicheEleve
import fr.scolia.mobile.core.Lecture
import fr.scolia.mobile.core.NiveauEchelle
import fr.scolia.mobile.core.Positionnement
import fr.scolia.mobile.core.PositionnerBody
import fr.scolia.mobile.core.annulerPositionnement
import fr.scolia.mobile.core.competencesCours
import fr.scolia.mobile.core.competencesCoursEleves
import fr.scolia.mobile.core.competencesEchelleElement
import fr.scolia.mobile.core.competencesNational
import fr.scolia.mobile.core.competencesPositionnements
import fr.scolia.mobile.core.competencesReferentiels
import fr.scolia.mobile.core.competencesVersion
import fr.scolia.mobile.core.listerEleves
import fr.scolia.mobile.core.positionner
import kotlinx.coroutines.launch
import java.time.LocalDate

// Compétences (socle 22, C10 avec C7). Mêmes règles que le web : le serveur décide de tout (droit, période, échelle) ;
// jamais de cache hors ligne . Lecture famille et élève : `CompetencesFamille`.

private fun <T> directe(v: T): Lecture<T> = Lecture(v, false, System.currentTimeMillis())

val ecranPositionnerCompetences = EcranDeclare(MODULE_POSITIONNER_COMPETENCES) { m, _, _ -> ChoixEleve(m) }

// ---------- Personnel : choisir un élève ----------

@Composable
private fun ChoixEleve(modele: AppModele) {
    var ouvert by remember { mutableStateOf<EleveLigne?>(null) }
    val actuel = ouvert
    if (actuel != null) {
        SuiviEleve(modele, actuel) { ouvert = null }
        return
    }
    var rapide by remember { mutableStateOf(false) }
    if (rapide) {
        SaisieRapide(modele) { rapide = false }
        return
    }
    val client = modele.client!!
    var saisie by remember { mutableStateOf("") }
    var terme by remember { mutableStateOf("") }
    var decalage by remember { mutableLongStateOf(0L) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Compétences des élèves")
        Button(onClick = { rapide = true }, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("competences-rapide")) {
            Text("Saisie rapide de toute une classe")
        }
        Text("Vous ne voyez que les élèves que vous avez le droit d'évaluer.", style = MaterialTheme.typography.bodyMedium)
        OutlinedTextField(
            saisie, { saisie = it },
            label = { Text("Nom ou prénom") },
            singleLine = true,
            isError = !FicheEleve.termeRecevable(saisie),
            supportingText = { if (!FicheEleve.termeRecevable(saisie)) Text("Au moins deux caractères.") },
            modifier = Modifier.fillMaxWidth().testTag("competences-recherche"),
        )
        Button(
            onClick = { if (FicheEleve.termeRecevable(saisie)) { terme = saisie.trim(); decalage = 0 } },
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("competences-chercher"),
        ) { Text("Rechercher") }
        Chargeur("competences-eleves|$terme|$decalage", modele::sessionPerdue, {
            directe(
                try {
                    client.listerEleves(terme, decalage)
                } catch (e: ErreurApi.Interdit) {
                    EleveListe()
                },
            )
        }) { l, _ ->
            Text(FicheEleve.resume(l), style = MaterialTheme.typography.bodyMedium)
            l.eleves.forEach { e ->
                Ligne(FicheEleve.nomComplet(e), e.classe)
                OutlinedButton(onClick = { ouvert = e }, modifier = Modifier.heightIn(min = 48.dp).testTag("competences-eleve-${e.id}")) { Text("Voir les compétences") }
                HorizontalDivider()
            }
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (l.decalage > 0) OutlinedButton(onClick = { decalage = maxOf(0L, decalage - FicheEleve.PAGE) }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Précédents") }
                if (FicheEleve.encore(l)) OutlinedButton(onClick = { decalage += FicheEleve.PAGE }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Suivants") }
            }
        }
    }
}

// ---------- Personnel : un élève ----------

@Composable
private fun SuiviEleve(modele: AppModele, eleve: EleveLigne, fermer: () -> Unit) {
    val client = modele.client!!
    var version by remember { mutableIntStateOf(0) }
    var aAnnuler by remember { mutableStateOf<Positionnement?>(null) }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre(FicheEleve.nomComplet(eleve))
        Chargeur("competences-${eleve.id}-$version", modele::sessionPerdue, {
            directe(
                try {
                    CompetencesPersonnel.classer(client.competencesPositionnements(eleve.id))
                } catch (e: ErreurApi.Interdit) {
                    null
                } catch (e: ErreurApi.Introuvable) {
                    null
                },
            )
        }) { liste, _ ->
            // 403 et 404 : même message, sans dire si l'élève existe.
            if (liste == null) {
                Text("Information non disponible.")
            } else {
                if (liste.isEmpty()) Text("Aucun positionnement pour cet élève.")
                liste.forEach { p ->
                    Ligne(CompetencesPersonnel.phrasePersonnel(p, ::dateFr), "Version ${p.version}")
                    if (CompetencesPersonnel.estActif(p)) {
                        OutlinedButton(onClick = { aAnnuler = p }, modifier = Modifier.heightIn(min = 48.dp)) { Text("Annuler") }
                    }
                    HorizontalDivider()
                }
            }
        }
        HorizontalDivider()
        FormulairePositionner(modele, eleve.id) { version++ }
        OutlinedButton(onClick = fermer, modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp)) { Text("Autre élève") }
    }
    aAnnuler?.let { p -> DialogueAnnulation(modele, p, { aAnnuler = null }) { aAnnuler = null; version++ } }
}

@Composable
private fun DialogueAnnulation(modele: AppModele, p: Positionnement, fermer: () -> Unit, fait: () -> Unit) {
    val client = modele.client!!
    var motif by remember { mutableStateOf("") }
    var erreur by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    AlertDialog(
        properties = DIALOGUE_SECURISE,
        onDismissRequest = { if (!envoi) fermer() },
        title = { Text("Annuler « ${p.elementLibelle} » ?") },
        text = {
            Column {
                Text("Rien n'est supprimé : le positionnement reste lisible, marqué annulé.")
                Choix("Motif", CompetencesPersonnel.MOTIFS_ANNULATION, motif, CompetencesPersonnel::libelleMotifAnnulation) { motif = it }
                MessageErreur(erreur)
            }
        },
        confirmButton = {
            TextButton(
                enabled = !envoi,
                onClick = {
                    if (motif.isEmpty()) {
                        erreur = "Choisissez un motif : une annulation en a toujours un."
                        return@TextButton
                    }
                    envoi = true
                    portee.launch {
                        erreur = null
                        try {
                            modele.cles.executer(CompetencesPersonnel.intentionAnnulation(p.id, motif)) { k -> client.annulerPositionnement(p.id, motif, k) }
                            fait()
                        } catch (e: ErreurApi.NonAuthentifie) {
                            modele.sessionPerdue()
                        } catch (e: ErreurApi.AppliTropAncienne) {
                            MiseAJour.exiger(e.message)
                        } catch (e: kotlinx.coroutines.CancellationException) {
                            throw e
                        } catch (e: ErreurApi.HorsLigne) {
                            erreur = CompetencesPersonnel.MESSAGE_COUPURE
                        } catch (e: Exception) {
                            erreur = e.message
                        } finally {
                            envoi = false
                        }
                    }
                },
            ) { Text("Annuler ce positionnement") }
        },
        dismissButton = { TextButton(enabled = !envoi, onClick = fermer) { Text("Retour") } },
    )
}

// ---------- Personnel : positionner ----------

@Composable
private fun FormulairePositionner(modele: AppModele, eleveId: String, apres: () -> Unit) {
    val client = modele.client!!
    var referentielId by remember { mutableStateOf("") }
    var elementId by remember { mutableStateOf("") }
    var statut by remember { mutableStateOf(CompetencesPersonnel.STATUT_POSITIONNE) }
    var echelleClasse by remember { mutableStateOf("maitrise") }
    var niveau by remember { mutableStateOf("") }
    var motif by remember { mutableStateOf("") }
    var erreurs by remember { mutableStateOf<Map<String, String>>(emptyMap()) }
    var erreur by remember { mutableStateOf<String?>(null) }
    var message by remember { mutableStateOf<String?>(null) }
    var envoi by remember { mutableStateOf(false) }
    val portee = rememberCoroutineScope()

    Titre("Positionner l'élève")
    Chargeur("competences-referentiels", modele::sessionPerdue, {
        val national = client.competencesNational()
        directe(national.echelles to client.competencesReferentiels().filter { CompetencesPersonnel.versionEnVigueur(it) != null })
    }) { (echelles, referentiels), _ ->
        if (referentiels.isEmpty()) {
            Text("Aucun référentiel en vigueur : demandez à la direction d'en publier un.")
            return@Chargeur
        }
        Choix("Référentiel", referentiels.map { it.id }, referentielId, { id -> referentiels.first { it.id == id }.let { "${it.code} — ${it.libelle}" } }) {
            referentielId = it; elementId = ""; niveau = ""
        }
        val referentiel = referentiels.firstOrNull { it.id == referentielId }
        val versionId = referentiel?.let { CompetencesPersonnel.versionEnVigueur(it)?.id }
        if (versionId != null) {
            Chargeur("competences-version-$versionId", modele::sessionPerdue, { directe(CompetencesPersonnel.elementsPositionnables(client.competencesVersion(versionId))) }) { elements: List<ElementCompetence>, _ ->
                if (elements.isEmpty()) Text("Cette version ne contient aucun élément à positionner.")
                Choix("Élément", elements.map { it.id }, elementId, { id -> elements.first { it.id == id }.let { "${it.code} — ${it.libelleOfficiel}" } }) {
                    elementId = it; niveau = ""
                }
            }
        }
        erreurs["element"]?.let { MessageErreur(it) }
        Choix("Statut", CompetencesPersonnel.STATUTS_SAISIE, statut, CompetencesPersonnel::libelleStatut) { statut = it; niveau = ""; motif = "" }
        Text("« Absent » et « dispensé » viennent de l'évaluation : ils ne se saisissent pas ici.", style = MaterialTheme.typography.bodySmall)
        erreurs["statut"]?.let { MessageErreur(it) }

        if (statut == CompetencesPersonnel.STATUT_POSITIONNE && elementId.isNotEmpty()) {
            // Échelle propre de l'élément (CECRL, LSL, acquis : C7) ; en cas d'erreur de lecture, l'échelle de l'année reste proposée.
            var propre by remember(elementId) { mutableStateOf<String?>(null) }
            LaunchedEffect(elementId) {
                propre = try {
                    client.competencesEchelleElement(elementId).echelle
                } catch (e: Exception) {
                    if (e is kotlinx.coroutines.CancellationException) throw e
                    null
                }
            }
            val imposee: EchelleCompetence? = CompetencesPersonnel.echelleImposee(echelles, propre)
            Text(CompetencesPersonnel.aideEchelle(imposee), style = MaterialTheme.typography.bodySmall)
            val echelle = imposee ?: run {
                Choix("Échelle de l'année", echelles.map { it.code }, echelleClasse, { c -> echelles.first { it.code == c }.libelle }) { echelleClasse = it; niveau = "" }
                echelles.firstOrNull { it.code == echelleClasse }
            }
            if (echelle != null) {
                val niveaux = CompetencesPersonnel.niveauxTries(echelle)
                Choix("Niveau", niveaux.map { it.code }, niveau, { c -> niveaux.first { it.code == c }.libelle }) { niveau = it }
            }
            erreurs["niveau"]?.let { MessageErreur(it) }
        }
        if (statut == CompetencesPersonnel.STATUT_NON_EVALUABLE) {
            Choix("Motif interne", CompetencesPersonnel.MOTIFS_NON_EVALUABLE, motif, CompetencesPersonnel::libelleMotifNonEvaluable) { motif = it }
            Text("Visible de l'équipe seulement : ni la famille ni l'élève ne le voient.", style = MaterialTheme.typography.bodySmall)
            erreurs["motif"]?.let { MessageErreur(it) }
        }
        MessageErreur(erreur)
        message?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
        Button(
            enabled = !envoi,
            modifier = Modifier.fillMaxWidth().heightIn(min = 48.dp).testTag("competences-enregistrer"),
            onClick = {
                val saisie = CompetencesPersonnel.verifier(eleveId, elementId.ifEmpty { null }, statut, niveau, motif, LocalDate.now().toString())
                erreurs = saisie.erreurs
                val corps = saisie.corps ?: return@Button
                envoi = true
                portee.launch {
                    erreur = null
                    message = null
                    try {
                        val p = modele.cles.executer(CompetencesPersonnel.intention(corps)) { k -> client.positionner(corps, k) }
                        message = if (p.version > 1) "Positionnement corrigé (version ${p.version})." else "Positionnement enregistré."
                        niveau = ""
                        motif = ""
                        apres()
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: ErreurApi.HorsLigne) {
                        erreur = CompetencesPersonnel.MESSAGE_COUPURE
                    } catch (e: Exception) {
                        erreur = e.message
                    } finally {
                        envoi = false
                    }
                }
            },
        ) { Text("Enregistrer le positionnement") }
    }
}

// ---------- Personnel : saisie rapide (un élément, un geste par élève, CMP-120) ----------

@Composable
private fun SaisieRapide(modele: AppModele, fermer: () -> Unit) {
    val client = modele.client!!
    var coursId by remember { mutableStateOf("") }
    var referentielId by remember { mutableStateOf("") }
    var elementId by remember { mutableStateOf("") }
    var echelleClasse by remember { mutableStateOf("maitrise") }
    Column(Modifier.verticalScroll(rememberScrollState()), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Titre("Saisie rapide")
        OutlinedButton(onClick = fermer, modifier = Modifier.heightIn(min = 48.dp)) { Text("Retour à la recherche d'un élève") }
        Chargeur("competences-cours", modele::sessionPerdue, {
            val cours = client.competencesCours()
            val referentiels = client.competencesReferentiels().filter { CompetencesPersonnel.versionEnVigueur(it) != null }
            directe(Triple(cours, referentiels, client.competencesNational().echelles))
        }) { (cours, referentiels, echelles), _ ->
            if (cours.isEmpty()) {
                Text("Aucun cours ne vous est attribué aujourd'hui.")
                return@Chargeur
            }
            Choix("Cours", cours.map { it.id }, coursId, { id -> cours.first { it.id == id }.let { "${it.cibleCode} — ${it.libelle}" } }) { coursId = it }
            if (coursId.isEmpty()) return@Chargeur
            Choix("Référentiel", referentiels.map { it.id }, referentielId, { id -> referentiels.first { it.id == id }.let { "${it.code} — ${it.libelle}" } }) {
                referentielId = it; elementId = ""
            }
            val versionId = referentiels.firstOrNull { it.id == referentielId }?.let { CompetencesPersonnel.versionEnVigueur(it)?.id }
                ?: return@Chargeur
            Chargeur("competences-rapide-version-$versionId", modele::sessionPerdue, {
                directe(CompetencesPersonnel.elementsPositionnables(client.competencesVersion(versionId)))
            }) { elements: List<ElementCompetence>, _ ->
                Choix("Élément observé", elements.map { it.id }, elementId, { id -> elements.first { it.id == id }.let { "${it.code} — ${it.libelleOfficiel}" } }) {
                    elementId = it
                }
            }
            if (elementId.isEmpty()) return@Chargeur
            Chargeur("competences-rapide-$coursId-$elementId", modele::sessionPerdue, {
                directe(client.competencesEchelleElement(elementId).echelle to client.competencesCoursEleves(coursId))
            }) { (propre, eleves), _ ->
                val imposee = CompetencesPersonnel.echelleImposee(echelles, propre)
                val echelle = imposee ?: run {
                    Choix("Échelle de l'année", echelles.map { it.code }, echelleClasse, { c -> echelles.first { it.code == c }.libelle }) { echelleClasse = it }
                    echelles.firstOrNull { it.code == echelleClasse }
                } ?: return@Chargeur
                Text("Un geste enregistre aussitôt ; un second le corrige.", style = MaterialTheme.typography.bodySmall)
                if (eleves.isEmpty()) Text("Aucun élève de ce cours à évaluer.")
                eleves.forEach { e -> LigneRapide(modele, e, elementId, CompetencesPersonnel.niveauxTries(echelle)) }
            }
        }
    }
}

@Composable
private fun LigneRapide(modele: AppModele, eleve: EleveCours, elementId: String, niveaux: List<NiveauEchelle>) {
    val client = modele.client!!
    var fait by remember(eleve.eleveId, elementId) { mutableStateOf("") }
    var erreur by remember(eleve.eleveId, elementId) { mutableStateOf<String?>(null) }
    var envoi by remember(eleve.eleveId, elementId) { mutableStateOf(false) }
    val portee = rememberCoroutineScope()
    Text("${eleve.nom} ${eleve.prenom}", style = MaterialTheme.typography.titleSmall)
    Row(Modifier.horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        niveaux.forEach { n ->
            val choisir: () -> Unit = {
                envoi = true
                erreur = null
                val corps = PositionnerBody(eleve.eleveId, elementId, null, CompetencesPersonnel.STATUT_POSITIONNE, n.code, null)
                portee.launch {
                    try {
                        modele.cles.executer(CompetencesPersonnel.intention(corps)) { k -> client.positionner(corps, k) }
                        fait = n.code
                    } catch (e: ErreurApi.NonAuthentifie) {
                        modele.sessionPerdue()
                    } catch (e: ErreurApi.AppliTropAncienne) {
                        MiseAJour.exiger(e.message)
                    } catch (e: kotlinx.coroutines.CancellationException) {
                        throw e
                    } catch (e: ErreurApi.HorsLigne) {
                        erreur = CompetencesPersonnel.MESSAGE_COUPURE
                    } catch (e: Exception) {
                        erreur = e.message
                    } finally {
                        envoi = false
                    }
                }
            }
            val modifier = Modifier.heightIn(min = 48.dp).testTag("rapide-${eleve.eleveId}-${n.code}")
            if (fait == n.code) {
                Button(choisir, modifier, enabled = !envoi) { Text("✓ ${n.libelle}") }
            } else {
                OutlinedButton(choisir, modifier, enabled = !envoi) { Text(n.libelle) }
            }
        }
    }
    MessageErreur(erreur)
    HorizontalDivider()
}

@Composable
private fun Choix(titre: String, valeurs: List<String>, courant: String, libelle: (String) -> String, choisir: (String) -> Unit) {
    Text(titre, style = MaterialTheme.typography.titleSmall)
    Column(Modifier.selectableGroup()) {
        valeurs.forEach { v ->
            Row(
                Modifier.fillMaxWidth().heightIn(min = 48.dp).selectable(selected = v == courant, role = Role.RadioButton, onClick = { choisir(v) }),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = v == courant, onClick = null)
                Text(libelle(v), Modifier.padding(start = 8.dp))
            }
        }
    }
}
