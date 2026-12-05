package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"os"

	"maumaugram/mtproto/internal/buildinfo"
	"maumaugram/mtproto/internal/clone"
	"maumaugram/mtproto/internal/telemetry"
	"maumaugram/mtproto/internal/tg"
)

func main() {
	if len(os.Args) < 2 {
		printUsage()
		return
	}

	switch os.Args[1] {
	case "version":
		fmt.Printf("teledisco-cli %s (commit %s)\n", buildinfo.Version, buildinfo.Commit)

	case "parse-link":
		fs := flag.NewFlagSet("parse-link", flag.ExitOnError)
		urlStr := fs.String("url", "", "URL Telegram (https://t.me/c/...)")
		_ = fs.Parse(os.Args[2:])
		res, err := tg.ParseTelegramLink(*urlStr)
		if err != nil {
			fmt.Fprintln(os.Stderr, err)
			os.Exit(1)
		}
		b, _ := json.MarshalIndent(res, "", "  ")
		fmt.Println(string(b))

	case "safe-name":
		fs := flag.NewFlagSet("safe-name", flag.ExitOnError)
		name := fs.String("name", "", "Nome bruto do arquivo")
		_ = fs.Parse(os.Args[2:])
		fmt.Println(clone.SafeName(*name, "sem_nome"))

	case "redact":
		fs := flag.NewFlagSet("redact", flag.ExitOnError)
		text := fs.String("text", "", "Texto de log para sanitizar")
		_ = fs.Parse(os.Args[2:])
		fmt.Println(telemetry.RedactString(*text))

	default:
		printUsage()
		os.Exit(2)
	}
}

func printUsage() {
	fmt.Println("MauMauGram CLI Headless (Windows / Linux Debian & ZorinOS)")
	fmt.Println("Comandos: version | parse-link --url <url> | safe-name --name <str> | redact --text <str>")
}
