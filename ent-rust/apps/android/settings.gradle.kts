// ScolIA — appli Android unique (D-003). Deux modules :
//  - `:core` : Kotlin pur (modèles, client API, droits → écrans, rattachement, passkey,
//    cache hors ligne). Compile et se teste sur n'importe quelle JVM.
//  - `:app`  : appli Jetpack Compose (Android SDK + dépôt Google Maven nécessaires).
// Sans accès au dépôt Google : `./gradlew -Pscolia.coreSeulement=true :core:test`.

pluginManagement {
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        // Miroir Google de Maven Central, essayé d'abord : Central refuse parfois les runners (429) sur les gros jars Robolectric.
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
        gradlePluginPortal()
    }
    plugins {
        id("com.android.application") version "8.11.1"
        id("org.jetbrains.kotlin.android") version "2.2.21"
        id("org.jetbrains.kotlin.jvm") version "2.2.21"
        id("org.jetbrains.kotlin.plugin.serialization") version "2.2.21"
        id("org.jetbrains.kotlin.plugin.compose") version "2.2.21"
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google {
            content {
                includeGroupByRegex("com\\.android.*")
                includeGroupByRegex("com\\.google.*")
                includeGroupByRegex("androidx.*")
            }
        }
        // Miroir Google de Maven Central, essayé d'abord : Central refuse parfois les runners (429) sur les gros jars Robolectric.
        maven("https://maven-central.storage-download.googleapis.com/maven2/")
        mavenCentral()
        // Seule dépendance hors Maven Central : `audioswitch` (gestion de la sortie audio), tirée par le SDK LiveKit et publiée
        // sur JitPack sous un identifiant de commit git (immuable). Dépôt limité à ce groupe, rien d'autre ne s'y résout.
        maven("https://jitpack.io") {
            content { includeGroup("com.github.davidliu") }
        }
    }
}

rootProject.name = "scolia-android"

include(":core")
if (providers.gradleProperty("scolia.coreSeulement").orNull != "true") {
    include(":app")
}
